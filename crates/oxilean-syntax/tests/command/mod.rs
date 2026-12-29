//! Shared parts of the gates of the syntax commands (task 4.1): the constant source the
//! computed descriptions are compiled with, and the comparison of a handler's outcome with
//! Lean's records.
//!
//! # Where referenced constants come from ([`Overlay`])
//!
//! The descriptions a handler builds are compiled with the environment's layers **minus every
//! constant of the file being measured** (the Mathlib layer holds the file's own `def` and
//! `parser` records; they are hidden) plus the constants the handlers produced for the earlier
//! commands of the file. A description that refers to a constant of the file that no handler
//! produced (made by a command of another task) cannot be compiled; the command counts as "not
//! implemented: reference to an in-file constant of another task".

#![allow(dead_code)]

pub mod fixture_env;

use oxilean_syntax::command::outcome::{AliasRegistration, ParserDef};
use oxilean_syntax::command::pdef::tree_deps;
use oxilean_syntax::command::{
    CategoryRegistration, CommandEffect, ConstValue, Outcome, ParserRegistration,
};
use oxilean_syntax::grammar::{
    AliasDef, ConstDef, ConstSource, DefRecord, DescrTree, ExprTree, FirstTokensRecord, Grammar,
    MappingRecord,
};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{FirstTokens, LeadingIdentBehavior, ParserInfo};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, RwLock};

/// **The constant source of the gates**: the environment's layers, the file's own constants
/// hidden, the handlers' constants on top.
pub struct Overlay {
    base: Arc<Grammar>,
    hidden: HashSet<Name>,
    hidden_categories: HashSet<Name>,
    hide: bool,
    own: RwLock<HashMap<Name, ConstDef>>,
    /// The sides of the handlers' parser-typed constants (task 4.5).
    own_leading: RwLock<HashMap<Name, bool>>,
    own_categories: RwLock<HashSet<Name>>,
    /// Aliases a handler put in force in the declaring file (never in Lean; the planted fault
    /// `AliasInDeclaringFile`).
    own_aliases: RwLock<HashMap<Name, AliasDef>>,
}

impl Overlay {
    /// The overlay over `base` hiding `hidden` constants and categories; `hide = false` is the
    /// planted fault that serves them from the base.
    pub fn new(
        base: Arc<Grammar>,
        hidden: HashSet<Name>,
        hidden_categories: HashSet<Name>,
        hide: bool,
    ) -> Overlay {
        Overlay {
            base,
            hidden,
            hidden_categories,
            hide,
            own: RwLock::new(HashMap::new()),
            own_leading: RwLock::new(HashMap::new()),
            own_categories: RwLock::new(HashSet::new()),
            own_aliases: RwLock::new(HashMap::new()),
        }
    }

    /// The number of aliases in force in the declaring file (expected 0: an alias takes
    /// effect in the importers).
    pub fn in_file_aliases(&self) -> usize {
        self.own_aliases.read().expect("the overlay lock").len()
    }

    /// Adds what a handler produced: descriptions; the parser-typed definitions of task 4.5 as
    /// the grammar layers serve a `def` record (form `expr`: the walked body with its
    /// parameters; `opaque`: native code); the aliases a handler put in force here.
    pub fn add_effect(&self, effect: &CommandEffect) {
        let mut own = self.own.write().expect("the overlay lock");
        let mut leading = self.own_leading.write().expect("the overlay lock");
        for c in &effect.constants {
            match &c.value {
                ConstValue::Descr { trailing, tree } => {
                    own.insert(
                        c.name.clone(),
                        ConstDef::Descr {
                            trailing: *trailing,
                            tree: tree.clone(),
                        },
                    );
                }
                ConstValue::Parser(def) => {
                    let value = match (&def.record.params, &def.record.body) {
                        (Some(params), Some(body)) => ConstDef::Expr {
                            params: Arc::from(params.clone()),
                            body: Arc::new(body.clone()),
                        },
                        _ => ConstDef::Native,
                    };
                    own.insert(c.name.clone(), value);
                    leading.insert(c.name.clone(), !def.sig.trailing);
                }
                ConstValue::Category
                | ConstValue::Scalar(_)
                | ConstValue::MappingType
                | ConstValue::Mapping(_) => {}
            }
        }
        let mut aliases = self.own_aliases.write().expect("the overlay lock");
        for a in effect.aliases.iter().filter(|a| a.in_force_here) {
            aliases.insert(
                a.alias.clone(),
                AliasDef {
                    decl: a.decl.clone(),
                    arity: a.arity,
                    value: Some(Arc::new(a.value.clone())),
                },
            );
        }
        let mut cats = self.own_categories.write().expect("the overlay lock");
        for cat in &effect.categories {
            cats.insert(cat.name.clone());
        }
    }

    /// Whether `name` is a constant of the file that the handlers did not produce. With hiding
    /// off (the planted fault) the overlay no longer knows the file's constants: such a
    /// reference is then served by Lean's own constant from the Mathlib layer.
    pub fn is_foreign_in_file(&self, name: &Name) -> bool {
        self.hide
            && self.hidden.contains(name)
            && !self
                .own
                .read()
                .expect("the overlay lock")
                .contains_key(name)
    }

    /// Whether a constant is the handlers'.
    pub fn is_own(&self, name: &Name) -> bool {
        self.own
            .read()
            .expect("the overlay lock")
            .contains_key(name)
    }

    fn hidden(&self, name: &Name) -> bool {
        self.hide && self.hidden.contains(name)
    }
}

impl ConstSource for Overlay {
    fn const_def(&self, name: &Name) -> Option<ConstDef> {
        if let Some(def) = self.own.read().expect("the overlay lock").get(name) {
            return Some(def.clone());
        }
        if self.hidden(name) {
            return None;
        }
        self.base.const_def(name)
    }

    fn alias(&self, alias: &Name) -> Option<AliasDef> {
        if let Some(a) = self
            .own_aliases
            .read()
            .expect("the overlay lock")
            .get(alias)
        {
            return Some(a.clone());
        }
        self.base.alias(alias)
    }

    fn is_category(&self, cat: &Name) -> bool {
        self.own_categories
            .read()
            .expect("the overlay lock")
            .contains(cat)
            || (!(self.hide && self.hidden_categories.contains(cat)) && self.base.is_category(cat))
    }

    fn mapping(&self, name: &Name) -> Option<Arc<MappingRecord>> {
        self.base.mapping(name)
    }

    fn leading(&self, name: &Name) -> Option<bool> {
        if let Some(ConstDef::Descr { trailing, .. }) =
            self.own.read().expect("the overlay lock").get(name)
        {
            return Some(!trailing);
        }
        if let Some(l) = self.own_leading.read().expect("the overlay lock").get(name) {
            return Some(*l);
        }
        if self.hidden(name) {
            return None;
        }
        self.base.leading(name)
    }
}

/// The field names the gates compare, in order (one expectation per field).
pub const PARSER_FIELDS: [&str; 14] = [
    "decl",
    "kind",
    "cat",
    "leading",
    "prec",
    "lhs_prec",
    "prio",
    "scope",
    "ns",
    "tree",
    "refs",
    "first_tokens",
    "filed",
    "tokens",
];

/// The fields of a `def` record of a syntax abbreviation.
pub const DEF_FIELDS: [&str; 3] = ["def.name", "def.tree", "def.trailing"];

/// The fields of a `category` record.
pub const CATEGORY_FIELDS: [&str; 3] = ["category.name", "category.decl", "category.behavior"];

/// The fields of the table deltas of the next command.
pub const DELTA_FIELDS: [&str; 6] = [
    "delta.tok_add",
    "delta.tok_del",
    "delta.akind_add",
    "delta.akind_del",
    "delta.cat_add",
    "delta.cat_del",
];

fn str_field(rec: &Value, f: &str) -> Option<String> {
    rec.get(f).and_then(Value::as_str).map(str::to_owned)
}

fn u_field(rec: &Value, f: &str) -> Option<u64> {
    rec.get(f).and_then(Value::as_u64)
}

fn name_field(rec: &Value, f: &str) -> Option<Name> {
    str_field(rec, f).and_then(|s| Name::from_display(&s).ok())
}

/// One field compared: its name, whether equal, the two values for the difference table.
#[derive(Clone, Debug)]
pub struct FieldCheck {
    pub field: &'static str,
    pub equal: bool,
    pub lean: String,
    pub ours: String,
}

fn check<T: PartialEq + std::fmt::Debug>(
    out: &mut Vec<FieldCheck>,
    field: &'static str,
    lean: T,
    ours: T,
) {
    out.push(FieldCheck {
        field,
        equal: lean == ours,
        lean: format!("{lean:?}"),
        ours: format!("{ours:?}"),
    });
}

/// The record's tree as a description (`tree_form` / `form` `descr`).
pub fn record_tree(rec: &Value) -> Option<DescrTree> {
    serde_json::from_value(rec.get("tree")?.clone()).ok()
}

/// The first tokens of a record.
pub fn record_first_tokens(rec: &Value) -> Option<FirstTokens> {
    let r: FirstTokensRecord = serde_json::from_value(rec.get("first_tokens")?.clone()).ok()?;
    Some(FirstTokens::from(&r))
}

/// The fields of a parser record that do not depend on the form of its tree: `decl` to `ns`.
fn parser_head_checks(reg: &ParserRegistration, rec: &Value) -> Vec<FieldCheck> {
    let mut out = Vec::new();
    check(
        &mut out,
        "decl",
        name_field(rec, "decl"),
        Some(reg.decl.clone()),
    );
    check(
        &mut out,
        "kind",
        name_field(rec, "kind"),
        Some(reg.kind.clone()),
    );
    check(
        &mut out,
        "cat",
        name_field(rec, "cat"),
        Some(reg.cat.clone()),
    );
    check(
        &mut out,
        "leading",
        rec.get("leading").and_then(Value::as_bool),
        Some(reg.leading),
    );
    check(
        &mut out,
        "prec",
        u_field(rec, "prec"),
        Some(u64::from(reg.prec)),
    );
    check(
        &mut out,
        "lhs_prec",
        u_field(rec, "lhs_prec"),
        reg.lhs_prec.map(u64::from),
    );
    check(
        &mut out,
        "prio",
        u_field(rec, "prio"),
        Some(u64::from(reg.prio)),
    );
    check(
        &mut out,
        "scope",
        str_field(rec, "scope"),
        Some(reg.attr_kind.dump_name().to_owned()),
    );
    check(
        &mut out,
        "ns",
        name_field(rec, "ns"),
        reg.attr_kind.namespace().cloned(),
    );
    out
}

/// The fields of a parser record the compiled parser gives: `first_tokens`, `filed`, `tokens`.
fn parser_info_checks(info: &ParserInfo, rec: &Value, out: &mut Vec<FieldCheck>) {
    check(
        out,
        "first_tokens",
        record_first_tokens(rec),
        Some(info.first_tokens.clone()),
    );
    let filed = if info.first_tokens.indexed_tokens().is_some() {
        "tokens"
    } else {
        "any"
    };
    check(
        out,
        "filed",
        str_field(rec, "filed"),
        Some(filed.to_owned()),
    );
    let rec_tokens: Option<Vec<String>> = rec.get("tokens").and_then(Value::as_array).map(|a| {
        a.iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    });
    let our_tokens: Vec<String> = info.tokens().iter().map(|t| t.to_string()).collect();
    check(out, "tokens", rec_tokens, Some(our_tokens));
}

fn rec_names(rec: &Value, f: &str) -> BTreeSet<String> {
    rec.get(f)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Compares a parser registration (with its compiled information and references) with a
/// `parser` record.
pub fn compare_parser(
    reg: &ParserRegistration,
    info: &ParserInfo,
    refs: &[Name],
    closure: &BTreeSet<String>,
    rec: &Value,
) -> Vec<FieldCheck> {
    let mut out = parser_head_checks(reg, rec);
    check(
        &mut out,
        "tree",
        record_tree(rec),
        Some((*reg.tree).clone()),
    );
    let rec_refs = rec_names(rec, "refs");
    // The dump's `refs` is its walker's dependency set (`St.deps`, filled by `enqueue` in the
    // dump tool's `GD/Walk.lean`), not a value Lean computes: besides the `ref`/`parser` nodes
    // of the tree it can hold constants those definitions refer to. Equal: the tree's direct
    // references are all in it, and everything in it is reachable from them.
    let our_refs: BTreeSet<String> = refs.iter().map(Name::to_string).collect();
    let fits = our_refs.is_subset(&rec_refs) && rec_refs.is_subset(closure);
    out.push(FieldCheck {
        field: "refs",
        equal: fits,
        lean: format!("{rec_refs:?}"),
        ours: format!("{our_refs:?} (closure {closure:?})"),
    });
    if fits && rec_refs != our_refs {
        out.push(FieldCheck {
            field: "refs.transitive",
            equal: true,
            lean: format!("{rec_refs:?}"),
            ours: format!("{our_refs:?}"),
        });
    }
    parser_info_checks(info, rec, &mut out);
    out
}

/// Compares the registration of a parser-typed constant by a parser attribute (task 4.5) with
/// its `parser` record of `tree_form` `expr`: the tree is the constant's walked value, `refs`
/// the constants it mentions (`St.deps` of the walk: exactly the tree's constants).
pub fn compare_expr_parser(
    reg: &ParserRegistration,
    info: &ParserInfo,
    body: &ExprTree,
    rec: &Value,
) -> Vec<FieldCheck> {
    let mut out = parser_head_checks(reg, rec);
    let rec_tree: Option<ExprTree> = rec
        .get("tree")
        .and_then(|t| serde_json::from_value(t.clone()).ok());
    check(
        &mut out,
        "tree_form",
        str_field(rec, "tree_form"),
        Some("expr".to_owned()),
    );
    check(&mut out, "tree", rec_tree, Some(body.clone()));
    let our_refs: BTreeSet<String> = tree_deps(body).iter().map(Name::to_string).collect();
    check(&mut out, "refs", rec_names(rec, "refs"), our_refs);
    parser_info_checks(info, rec, &mut out);
    out
}

/// The fields of the `def` record of a parser-typed definition (task 4.5).
pub const PDEF_FIELDS: [&str; 10] = [
    "pdef.name",
    "pdef.form",
    "pdef.params",
    "pdef.body",
    "pdef.refs",
    "pdef.reason",
    "pdef.type_pp",
    "pdef.module",
    "pdef.line",
    "pdef.end_line",
];

/// The fields of an `alias` record (task 4.5).
pub const ALIAS_FIELDS: [&str; 7] = [
    "alias.alias",
    "alias.decl",
    "alias.kind",
    "alias.value",
    "alias.arity",
    "alias.stack_size",
    "alias.auto_group_args",
];

/// Compares a parser-typed definition evaluated from its source with its `def` record; the
/// record's lines are the range of the declaring command (`addDeclarationRangesForBuiltin`
/// over the whole command, doc comment and attributes included). A field `not_computable`
/// names (the list written before the first run) is not compared; it is returned.
pub fn compare_pdef(
    def: &ParserDef,
    rec: &Value,
    lines: (usize, usize),
    not_computable: &dyn Fn(&Name, &str) -> bool,
) -> (Vec<FieldCheck>, Vec<&'static str>) {
    let mut out = Vec::new();
    let mut skipped = Vec::new();
    let r = &def.record;
    let lean: Option<DefRecord> = serde_json::from_value(rec.clone()).ok();
    let Some(l) = lean else {
        out.push(FieldCheck {
            field: "pdef.name",
            equal: false,
            lean: format!("unreadable def record {rec}"),
            ours: r.name.to_string(),
        });
        return (out, skipped);
    };
    let name = r.name.clone();
    let mut cmp = |field: &'static str, equal: bool, lean: String, ours: String| {
        if not_computable(&name, field.trim_start_matches("pdef.")) {
            skipped.push(field);
            return;
        }
        out.push(FieldCheck {
            field,
            equal,
            lean,
            ours,
        });
    };
    macro_rules! field {
        ($f:literal, $l:expr, $o:expr) => {
            cmp($f, $l == $o, format!("{:?}", $l), format!("{:?}", $o))
        };
    }
    field!("pdef.name", l.name, r.name);
    field!("pdef.form", l.form, r.form);
    field!("pdef.params", l.params, r.params);
    field!("pdef.body", l.body, r.body);
    field!("pdef.refs", l.refs, r.refs);
    field!("pdef.reason", l.reason, r.reason);
    field!("pdef.type_pp", l.type_pp, r.type_pp);
    field!("pdef.module", l.module, r.module);
    let ours_line = u32::try_from(lines.0).ok();
    let ours_end = u32::try_from(lines.1).ok();
    field!("pdef.line", l.line, ours_line);
    field!("pdef.end_line", l.end_line, ours_end);
    (out, skipped)
}

/// Compares an alias registration with the `alias` record of the module (the importers' side).
pub fn compare_alias(a: &AliasRegistration, rec: &Value) -> Vec<FieldCheck> {
    let mut out = Vec::new();
    check(
        &mut out,
        "alias.alias",
        name_field(rec, "alias"),
        Some(a.alias.clone()),
    );
    check(
        &mut out,
        "alias.decl",
        name_field(rec, "decl"),
        Some(a.decl.clone()),
    );
    check(
        &mut out,
        "alias.kind",
        name_field(rec, "kind"),
        Some(a.kind.clone()),
    );
    let rec_value: Option<ExprTree> = rec
        .get("value")
        .and_then(|t| serde_json::from_value(t.clone()).ok());
    check(&mut out, "alias.value", rec_value, Some(a.value.clone()));
    check(
        &mut out,
        "alias.arity",
        u_field(rec, "arity"),
        Some(u64::from(a.arity)),
    );
    check(
        &mut out,
        "alias.stack_size",
        u_field(rec, "stack_size"),
        a.stack_size,
    );
    check(
        &mut out,
        "alias.auto_group_args",
        rec.get("auto_group_args").and_then(Value::as_bool),
        Some(a.auto_group_args),
    );
    out
}

/// Compares the constant of a syntax abbreviation with its `def` record.
pub fn compare_def(name: &Name, tree: &DescrTree, trailing: bool, rec: &Value) -> Vec<FieldCheck> {
    let mut out = Vec::new();
    check(
        &mut out,
        "def.name",
        name_field(rec, "name"),
        Some(name.clone()),
    );
    check(&mut out, "def.tree", record_tree(rec), Some(tree.clone()));
    check(
        &mut out,
        "def.trailing",
        rec.get("trailing")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        trailing,
    );
    out
}

fn behavior_name(b: LeadingIdentBehavior) -> &'static str {
    match b {
        LeadingIdentBehavior::Default => "default",
        LeadingIdentBehavior::Symbol => "symbol",
        LeadingIdentBehavior::Both => "both",
    }
}

/// Compares a declared category with its `category` record.
pub fn compare_category(cat: &CategoryRegistration, rec: &Value) -> Vec<FieldCheck> {
    let mut out = Vec::new();
    check(
        &mut out,
        "category.name",
        name_field(rec, "name"),
        Some(cat.name.clone()),
    );
    check(
        &mut out,
        "category.decl",
        name_field(rec, "decl"),
        Some(cat.decl_name.clone()),
    );
    check(
        &mut out,
        "category.behavior",
        str_field(rec, "behavior"),
        Some(behavior_name(cat.behavior).to_owned()),
    );
    out
}

/// The deltas of the next command's record against the computed ones.
pub fn compare_delta(
    gold: [&[String]; 6],
    tok_add: &BTreeSet<String>,
    akind_add: &BTreeSet<String>,
    cat_add: &BTreeSet<String>,
) -> Vec<FieldCheck> {
    let set = |l: &[String]| l.iter().cloned().collect::<BTreeSet<String>>();
    let empty = BTreeSet::new();
    let mut out = Vec::new();
    check(&mut out, "delta.tok_add", set(gold[0]), tok_add.clone());
    check(&mut out, "delta.tok_del", set(gold[1]), empty.clone());
    check(&mut out, "delta.akind_add", set(gold[2]), akind_add.clone());
    check(&mut out, "delta.akind_del", set(gold[3]), empty.clone());
    check(&mut out, "delta.cat_add", set(gold[4]), cat_add.clone());
    check(&mut out, "delta.cat_del", set(gold[5]), empty);
    out
}

/// The constants reachable from `refs` through the `ref`/`parser` nodes of the descriptions
/// `source` holds (the references themselves included).
pub fn ref_closure(source: &dyn ConstSource, refs: &[Name]) -> BTreeSet<String> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut stack: Vec<Name> = refs.to_vec();
    while let Some(n) = stack.pop() {
        if !seen.insert(n.to_string()) {
            continue;
        }
        match source.const_def(&n) {
            Some(ConstDef::Descr { tree, .. }) => tree_refs(&tree, &mut stack),
            Some(ConstDef::Expr { body, .. }) => stack.extend(tree_deps(&body)),
            _ => {}
        }
    }
    seen
}

/// The first in-file constant no handler produced that the descriptions reach, with the
/// direct reference it is reached through when that is another constant (`(root, via)`).
pub fn foreign_root(overlay: &Overlay, refs: &[Name]) -> Option<(Name, Option<Name>)> {
    for r in refs {
        if overlay.is_foreign_in_file(r) {
            return Some((r.clone(), None));
        }
        for n in ref_closure(overlay, std::slice::from_ref(r)) {
            let Ok(n) = Name::from_display(&n) else {
                continue;
            };
            if overlay.is_foreign_in_file(&n) {
                return Some((n, Some(r.clone())));
            }
        }
    }
    None
}

/// The not-implemented reason for a description reaching `root` (through `via`).
pub fn foreign_reason(root: &Name, via: Option<&Name>) -> String {
    match via {
        Some(v) => format!("reference to an in-file constant of another task ({root} via {v})"),
        None => format!("reference to an in-file constant of another task ({root})"),
    }
}

/// The constants a description refers to (`ref` and `parser` nodes), in order.
pub fn tree_refs(tree: &DescrTree, out: &mut Vec<Name>) {
    match tree {
        DescrTree::Ref { decl } | DescrTree::Parser { decl } => out.push(decl.clone()),
        DescrTree::Unary { p, .. }
        | DescrTree::Node { p, .. }
        | DescrTree::TrailingNode { p, .. }
        | DescrTree::NodeWithAntiquot { p, .. } => tree_refs(p, out),
        DescrTree::Binary { p, q, .. } => {
            tree_refs(p, out);
            tree_refs(q, out);
        }
        DescrTree::SepBy { p, psep, .. } | DescrTree::SepBy1 { p, psep, .. } => {
            tree_refs(p, out);
            tree_refs(psep, out);
        }
        _ => {}
    }
}

/// The tally of a pass: per field the commands compared and the differences, per outcome and
/// per reason the counts.
#[derive(Clone, Debug, Default)]
pub struct Tally {
    pub owned: u64,
    pub by_kind: BTreeMap<String, u64>,
    pub outcomes: BTreeMap<String, u64>,
    pub not_implemented: BTreeMap<String, u64>,
    pub elab_errors: BTreeMap<String, u64>,
    pub compared: BTreeMap<&'static str, u64>,
    pub differ: BTreeMap<&'static str, u64>,
    pub commands_equal: u64,
    pub commands_differ: u64,
    pub record_shape: BTreeMap<String, u64>,
    pub delta_compared: u64,
    /// Elaboration errors where Lean reported an error for the command and wrote no record.
    pub elab_agree: u64,
    /// Elaboration errors where Lean did not.
    pub elab_disagree: u64,
    /// Abbreviations whose `def` record the dump does not hold (it writes the definitions
    /// that registered parsers refer to).
    pub def_not_dumped: u64,
    pub delta_not_observable: u64,
    pub samples: Vec<String>,
}

impl Tally {
    /// Counts an outcome.
    pub fn outcome(&mut self, o: &Outcome) {
        *self.outcomes.entry(o.label().to_owned()).or_insert(0) += 1;
        match o {
            Outcome::NotImplemented(r) => {
                *self.not_implemented.entry(r.0.clone()).or_insert(0) += 1;
            }
            Outcome::ElabError(m) => {
                *self.elab_errors.entry(m.text.clone()).or_insert(0) += 1;
            }
            _ => {}
        }
    }

    /// Counts a command's field checks; `where_` names the command in samples.
    pub fn checks(&mut self, where_: &str, checks: &[FieldCheck]) -> bool {
        let mut all = true;
        for c in checks {
            *self.compared.entry(c.field).or_insert(0) += 1;
            if !c.equal {
                all = false;
                *self.differ.entry(c.field).or_insert(0) += 1;
                if self.samples.len() < 200 {
                    self.samples.push(format!(
                        "{where_}\t{}\tlean={}\tours={}",
                        c.field, c.lean, c.ours
                    ));
                }
            }
        }
        all
    }

    /// Counts a record-shape problem (a command whose records are not the expected ones).
    pub fn shape(&mut self, what: impl Into<String>) {
        *self.record_shape.entry(what.into()).or_insert(0) += 1;
    }
}
