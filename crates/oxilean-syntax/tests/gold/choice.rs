//! **The choice-order prediction** shared by the choice gates (task 2.1 `gold_choice`, task 2.2
//! `gold_context`): the shape of a record that decides its group, the choice nodes of a tree
//! with the `open … in` groups enclosing them, and the predicted order of their children.

use super::builder::CompiledParsers;
use super::dump::{DumpRoot, FileDump, RawParser, Resolution};
use super::reader::split_entry;
use super::scoped::parse_time_opened_namespaces;
use oxilean_syntax::env::{ActiveParser, EntryTier, OrderedState};
use oxilean_syntax::module::ModuleOrder;
use oxilean_syntax::name::Name;
use oxilean_syntax::syntax::Syntax;
use std::collections::{BTreeMap, HashMap};

/// The shape of a record that decides its group.
#[derive(Clone)]
pub struct Shape {
    pub cat: Name,
    pub decl: Name,
    pub leading: bool,
    pub filed_any: bool,
    pub scoped_ns: Option<Name>,
    pub reg_module: Name,
    pub reg_index: u32,
    pub local: bool,
}

impl Shape {
    pub fn of(p: &RawParser, local: bool) -> Shape {
        Shape {
            cat: p.cat.clone(),
            decl: p.decl.clone(),
            leading: p.leading,
            filed_any: p.filed.as_deref() == Some("any"),
            scoped_ns: (p.scope == "scoped").then(|| p.ns.clone()).flatten(),
            reg_module: p.reg_module.clone(),
            reg_index: p.reg_index.unwrap_or(0),
            local,
        }
    }

    /// The group (0 tried first).
    pub fn group(&self) -> u8 {
        match (self.leading, self.filed_any) {
            (true, true) | (false, false) => 0,
            _ => 1,
        }
    }
}

/// Node kind → the records producing it.
pub type KindIndex = HashMap<Name, Vec<Shape>>;

pub fn index(parsers: &[RawParser], local: bool, out: &mut KindIndex) {
    for p in parsers {
        let kind = p.kind.clone().unwrap_or_else(|| p.decl.clone());
        out.entry(kind).or_default().push(Shape::of(p, local));
    }
}

pub fn is_antiquot(kind: &Name) -> bool {
    let k = kind.to_string();
    k.ends_with(".antiquot")
        || k.ends_with(".antiquot_scope")
        || k.ends_with(".antiquot_suffix_splice")
}

/// A choice node with the open declarations enclosing it (oldest first).
pub struct Choice {
    pub kinds: Vec<Name>,
    pub opens: Vec<Vec<Name>>,
}

pub const OPEN_DECLS: [&str; 5] = [
    "Lean.Parser.Command.openScoped",
    "Lean.Parser.Command.openSimple",
    "Lean.Parser.Command.openOnly",
    "Lean.Parser.Command.openHiding",
    "Lean.Parser.Command.openRenaming",
];

pub fn is_open_decl(stx: &Syntax) -> bool {
    matches!(stx, Syntax::Node(n) if OPEN_DECLS.contains(&n.kind.to_string().as_str()))
}

pub fn choices(stx: &Syntax, opens: &mut Vec<Vec<Name>>, out: &mut Vec<Choice>) {
    let Syntax::Node(n) = stx else { return };
    if n.kind == Name::mk_simple("choice") {
        let kinds = n
            .args
            .iter()
            .filter_map(|a| match a {
                Syntax::Node(c) => Some(c.kind.clone()),
                _ => None,
            })
            .collect();
        out.push(Choice {
            kinds,
            opens: opens.clone(),
        });
    }
    // `open … in` of the command level (`Command.in` whose prefix is an `open`) and of the term
    // and tactic levels (a node whose second child is an open declaration): the last child is
    // parsed with the namespaces activated.
    let mut scope: Option<(usize, Vec<Name>)> = None;
    if n.kind.to_string() == "Lean.Parser.Command.in" {
        if let Some(Syntax::Node(prefix)) = n.args.first() {
            if prefix.kind.to_string() == "Lean.Parser.Command.open" {
                let mut ns = Vec::new();
                parse_time_opened_namespaces(&n.args[0], &mut ns);
                scope = Some((n.args.len() - 1, ns));
            }
        }
    } else if n.kind.to_string() != "Lean.Parser.Command.open"
        && n.args.get(1).is_some_and(is_open_decl)
    {
        let mut ns = Vec::new();
        parse_time_opened_namespaces(&n.args[1], &mut ns);
        scope = Some((n.args.len() - 1, ns));
    }
    for (k, a) in n.args.iter().enumerate() {
        match &scope {
            Some((last, ns)) if k == *last => {
                opens.push(ns.clone());
                choices(a, opens, out);
                opens.pop();
            }
            _ => choices(a, opens, out),
        }
    }
}

pub fn join(kinds: &[Name]) -> String {
    kinds
        .iter()
        .map(|k| k.to_string())
        .collect::<Vec<_>>()
        .join(" | ")
}

/// The active entry of a registration, with the parser the file's builder makes from its
/// record (W8 leftovers, L1: the information the crate's compiler computes); a registration
/// whose parser cannot be built fails the gate.
pub fn entry_of(
    builder: &CompiledParsers,
    cat: &Name,
    decl: &Name,
    leading: bool,
    prio: u32,
) -> ActiveParser {
    ActiveParser {
        cat: cat.clone(),
        decl: decl.clone(),
        leading,
        prio,
        parser: builder
            .parser(cat, decl)
            .unwrap_or_else(|e| panic!("{cat}:{decl}: no parser: {e}")),
    }
}

pub fn insert_header(
    state: &mut OrderedState,
    builder: &CompiledParsers,
    fd: &mut FileDump<'_>,
    dump: &DumpRoot,
    order: &ModuleOrder,
    entry: &str,
    module_pos: &dyn Fn(&Name, &ModuleOrder) -> u32,
) {
    let (cat, decl) = split_entry(entry);
    let cat = Name::from_display(cat).expect("a category");
    let decl = Name::from_display(decl).expect("a name");
    let Some(r) = fd.resolve(&cat, &decl, Resolution::Decl) else {
        return;
    };
    let spec = r.spec.as_ref().expect("a registration");
    let reg_index = spec.reg_index.unwrap_or(0);
    let tier = if spec.builtin {
        EntryTier::Builtin {
            module: dump
                .core_modules
                .get(&spec.reg_module)
                .copied()
                .unwrap_or(u32::MAX),
            reg_index,
        }
    } else {
        EntryTier::Imported {
            module: module_pos(&spec.reg_module, order),
            reg_index,
        }
    };
    state
        .insert(
            tier,
            entry_of(builder, &cat, &decl, spec.leading, spec.prio),
        )
        .unwrap_or_else(|e| panic!("header: {e}"));
}

pub type Prediction = (Name, Vec<Name>, String);

/// The predicted order of the children `kinds` of a choice node.
pub fn predict(
    kinds: &[Name],
    index: &KindIndex,
    state: &OrderedState,
    opened: &[Vec<Name>],
    order: &ModuleOrder,
    module_pos: &dyn Fn(&Name, &ModuleOrder) -> u32,
) -> Option<Prediction> {
    // Per category, the entry each child kind takes there: an active one (the newest), else one
    // activated by an enclosing `open … in` (the innermost).
    let mut per_cat: BTreeMap<Name, Vec<(Shape, EntryTier)>> = BTreeMap::new();
    let mut cats: Option<Vec<Name>> = None;
    let mut found: Vec<BTreeMap<Name, (Shape, EntryTier)>> = Vec::new();
    for kind in kinds {
        let mut by_cat: BTreeMap<Name, (Shape, EntryTier)> = BTreeMap::new();
        for shape in index.get(kind).map(Vec::as_slice).unwrap_or_default() {
            let tier = state.tier_of(&shape.cat, &shape.decl).or_else(|| {
                let ns = shape.scoped_ns.as_ref()?;
                let depth = opened.iter().rposition(|group| group.contains(ns))?;
                Some(EntryTier::OpenIn {
                    seq: u32::try_from(depth).unwrap_or(u32::MAX),
                    module: if shape.local {
                        u32::MAX
                    } else {
                        module_pos(&shape.reg_module, order)
                    },
                    index: shape.reg_index,
                })
            });
            if let Some(tier) = tier {
                let newer = by_cat.get(&shape.cat).is_none_or(|(_, t)| tier > *t);
                if newer {
                    by_cat.insert(shape.cat.clone(), (shape.clone(), tier));
                }
            }
        }
        let these: Vec<Name> = by_cat.keys().cloned().collect();
        cats = Some(match cats {
            None => these,
            Some(c) => c.into_iter().filter(|x| these.contains(x)).collect(),
        });
        found.push(by_cat);
    }
    let cats = cats.unwrap_or_default();
    let term = Name::mk_simple("term");
    let cat = if cats.contains(&term) {
        term
    } else {
        cats.first()?.clone()
    };
    for f in &found {
        per_cat
            .entry(cat.clone())
            .or_default()
            .push(f.get(&cat)?.clone());
    }
    let entries = per_cat.remove(&cat)?;
    let mut idx: Vec<usize> = (0..kinds.len()).collect();
    idx.sort_by(|&a, &b| {
        let (sa, ta) = &entries[a];
        let (sb, tb) = &entries[b];
        sa.group().cmp(&sb.group()).then(tb.cmp(ta))
    });
    let keys = idx
        .iter()
        .map(|&i| format!("{}:{:?}", entries[i].0.group(), entries[i].1))
        .collect::<Vec<_>>()
        .join(" | ");
    Some((cat, idx.iter().map(|&i| kinds[i].clone()).collect(), keys))
}
