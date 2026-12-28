//! **Who elaborates a command kind** (design W11, M2, "Commands without a handler", classes 1
//! to 3): the macros and command elaborators `elabCommand` (`Lean/Elab/Command.lean`, about
//! lines 774-860) finds for a kind that no handler of the registry and no rule of the tracker
//! takes.
//!
//! `elabCommand` expands a command with the macros of its kind first (`expandMacroImpl?`,
//! `Lean/Elab/Util.lean`, about line 160: the entries of `macroAttribute`, newest first, the next
//! one after `Macro.Exception.unsupportedSyntax`), then runs the elaborators of its kind (the
//! entries of `commandElabAttribute`, newest first, the next one after
//! `throwUnsupportedSyntax`), and logs "elaboration function for `k` has not been implemented"
//! when there is none. Both attributes are `KeyedDeclsAttribute`s
//! (`Lean/KeyedDeclsAttribute.lean`): a module's global and scoped entries are exported to its
//! importers (a `ScopedEnvExtension` without `exportEntry?`), its local entries are not.
//!
//! Where the entries come from:
//!
//! * the toolchain's (class 1): `data/core.cmdkinds.jsonl`
//!   ([`crate::grammar::embedded::CORE_CMDKINDS`], `grammardump cmdkinds --import Lean,Lake`):
//!   every command kind of `import Lean, Lake`, keyed by the node kind as parsed (the head of
//!   the parser's `ParserDescr`: `macro (name := _root_.X)` inside `namespace N` is the kind
//!   `N._root_.X`), from the global command category, the scoped command parsers (Lake's DSL)
//!   and the keys of both attribute tables, with its global and scoped macro and elaborator
//!   entries (step S4f; before it the dump keyed by declaration name and missed the scoped
//!   kinds); what the driver does with each kind is the crate-private table
//!   `frontend::decisions`, checked against this data both ways;
//! * an imported module's (classes 2 and 3): the module summary's
//!   [`super::summary::ModuleSummary::command_rules`] ([`ImportedRules::of_order`]); a summary
//!   that does not record them leaves every command whose kind an import could have a rule for
//!   unknown;
//! * the file's own: [`super::rules::OwnRules`].

use super::layered::ModuleSource;
use super::summary::SummaryScope;
use crate::command::cmd_macro::CommandMacro;
use crate::grammar::embedded::CORE_CMDKINDS;
use crate::module::ModuleOrder;
use crate::name::{Name, NameComponent};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

/// One record of `data/core.cmdkinds.jsonl` (the fields `command_cat` and the entries'
/// `decl` and `module` are not read: only the counts decide).
#[derive(Deserialize)]
struct KindRecord {
    kind: Name,
    macros: Vec<serde::de::IgnoredAny>,
    elabs: Vec<serde::de::IgnoredAny>,
}

/// The toolchain's macros and elaborators of a command kind (counts of the global entries).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ToolchainKind {
    /// Entries of `macroAttribute`.
    pub(crate) macros: usize,
    /// Entries of `commandElabAttribute`.
    pub(crate) elabs: usize,
}

/// The command kinds of `data/core.cmdkinds.jsonl`, read once. An unreadable record is a
/// defect of the shipped data: the test `cmdkinds_data_reads` checks every line.
pub(crate) fn toolchain_kinds() -> &'static HashMap<Name, ToolchainKind> {
    static CELL: OnceLock<HashMap<Name, ToolchainKind>> = OnceLock::new();
    CELL.get_or_init(|| {
        CORE_CMDKINDS
            .lines()
            .filter_map(|l| serde_json::from_str::<KindRecord>(l).ok())
            .map(|r| {
                (
                    r.kind,
                    ToolchainKind {
                        macros: r.macros.len(),
                        elabs: r.elabs.len(),
                    },
                )
            })
            .collect()
    })
}

/// The declarations of the toolchain's macro entries for `kind`, newest first (the table's
/// order, `data/core.cmdkinds.jsonl`; `expandMacroImpl?` tries them in this order); empty for a
/// kind without one.
pub(crate) fn toolchain_macro_decls(kind: &Name) -> &'static [Name] {
    #[derive(Deserialize)]
    struct Entry {
        decl: Name,
    }
    #[derive(Deserialize)]
    struct Record {
        kind: Name,
        macros: Vec<Entry>,
    }
    static CELL: OnceLock<HashMap<Name, Vec<Name>>> = OnceLock::new();
    CELL.get_or_init(|| {
        CORE_CMDKINDS
            .lines()
            .filter_map(|l| serde_json::from_str::<Record>(l).ok())
            .map(|r| (r.kind, r.macros.into_iter().map(|e| e.decl).collect()))
            .collect()
    })
    .get(kind)
    .map_or(&[], Vec::as_slice)
}

/// One rule an imported module adds for a kind.
#[derive(Clone, Debug)]
pub(crate) struct ImportedRule {
    /// The module that adds it.
    pub(crate) module: Name,
    /// An elaborator, not a macro.
    pub(crate) elab: bool,
    /// Where it is in force.
    pub(crate) scope: SummaryScope,
    /// The template of a `macro` command's rule: what the summary records of it.
    pub(crate) template: Option<Arc<CommandMacro>>,
}

/// The rules the imports of a file add, and the command kinds they register (the modules
/// outside the toolchain, in the module order).
#[derive(Clone, Debug, Default)]
pub(crate) struct ImportedRules {
    /// The rules of each kind, in the module order (the oldest first).
    by_kind: HashMap<Name, Vec<ImportedRule>>,
    /// Modules with a rule whose kind their producer could not name.
    any_kind: Vec<ImportedRule>,
    /// Modules whose summary does not record its rules (the first one).
    unrecorded: Option<Name>,
    /// The command kinds a module outside the toolchain registers, with that module.
    registered: HashMap<Name, Name>,
    /// The command kinds of the toolchain's parser records (scoped ones included).
    toolchain_registered: HashSet<Name>,
    /// The kinds of every category a module outside the toolchain registers (step S4n,
    /// entry 3: a rule on one of them is no rule on a toolchain kind).
    registered_any: HashSet<Name>,
    /// The kinds the toolchain's parser records put in the categories `tactic` and `conv`
    /// (step S4n, entry 3 (c): what E1 to E3 elaborate holds no tactic block).
    toolchain_tactic_kinds: HashSet<Name>,
    /// [`ImportedRules::foreign_rule`] computed once at import (without and with the tactic
    /// categories): the imports do not change while a file is read.
    foreign: [Option<String>; 2],
    /// The structures, inductive types and classes the modules outside the toolchain declare
    /// ([`super::summary::ModuleSummary::user_types`]; step S4n, entry 4).
    user_types: HashSet<Name>,
    /// The first instance of a module outside the toolchain whose conclusion is not shown
    /// harmless, or a summary that does not record them (step S4n, entry 4).
    foreign_instance: Option<String>,
    /// The first module of the closure outside the toolchain (step S4p, entry 2: its
    /// `attribute [class]` commands are not recorded, so the class table shows no toolchain
    /// head no class in its importers).
    outside_toolchain: Option<Name>,
    /// Every module of the closure outside the toolchain (step S4w, package 9, fix turn 1: a
    /// kind private to one of them is no toolchain kind, [`ImportedRules::foreign_rule`]).
    outside: HashSet<Name>,
}

/// The module of the private prefix of `name` (`_private.<module>.0`, `mkPrivateName`,
/// `Lean/PrivateName.lean`), when its root is one: the module that declared the name.
fn private_module(name: &Name) -> Option<Name> {
    let components = name.components();
    let (first, rest) = components.split_first()?;
    if !matches!(first, NameComponent::Str(s) if *s == "_private") {
        return None;
    }
    let end = rest
        .iter()
        .position(|c| matches!(c, NameComponent::Num(_)))?;
    let (module, mark) = rest.split_at(end);
    if module.is_empty() || !matches!(mark.first(), Some(NameComponent::Num(0))) {
        return None;
    }
    Some(
        module
            .iter()
            .fold(Name::anonymous(), |acc, c| Name::mk_component(&acc, *c)),
    )
}

/// What the imports say about a command of a kind no handler takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ImportedClass {
    /// A toolchain kind without a rule of the imports (class 1).
    Toolchain,
    /// A kind an imported module registered, with no macro and no elaborator anywhere: Lean's
    /// "elaboration function … has not been implemented".
    NoElaborator,
    /// A macro of an import may expand the command (class 2).
    Macro,
    /// Only elaborators of the imports may elaborate the command (class 3).
    Elab,
    /// The imports cannot say: a summary that does not record its rules (the module named), or
    /// a kind of unknown origin.
    Unknown(String),
}

impl ImportedRules {
    /// The rules and kinds of the modules of `order` that are not the toolchain's, read from
    /// `source`'s summaries.
    pub(crate) fn of_order(source: &dyn ModuleSource, order: &ModuleOrder) -> ImportedRules {
        let toolchain = source.toolchain();
        let mut out = ImportedRules::default();
        for m in order.modules() {
            let module = &m.module;
            if toolchain.has_data_of(module) {
                if let Some(summary) = toolchain.summary(module) {
                    for p in &summary.parsers {
                        if p.cat.eq_str("command") {
                            out.toolchain_registered
                                .insert(p.kind.clone().unwrap_or_else(|| p.decl.clone()));
                        }
                        if p.cat.eq_str("tactic") || p.cat.eq_str("conv") {
                            out.toolchain_tactic_kinds
                                .insert(p.kind.clone().unwrap_or_else(|| p.decl.clone()));
                        }
                    }
                }
                continue;
            }
            if source.is_toolchain_module(module) {
                // A toolchain module whose data is not shipped (`Lake.Load.Manifest`): the
                // header gap `data_not_shipped` covers it.
                continue;
            }
            out.outside_toolchain.get_or_insert_with(|| module.clone());
            out.outside.insert(module.clone());
            if !m.has_data {
                continue;
            }
            let Some(summary) = source.summary(module) else {
                continue;
            };
            for p in &summary.parsers {
                let kind = p.kind.clone().unwrap_or_else(|| p.decl.clone());
                if p.cat.eq_str("command") {
                    out.registered
                        .entry(kind.clone())
                        .or_insert_with(|| module.clone());
                }
                out.registered_any.insert(kind);
            }
            out.user_types
                .extend(summary.user_types.iter().flatten().cloned());
            if out.foreign_instance.is_none() {
                out.foreign_instance = match &summary.foreign_instances {
                    None => Some(format!(
                        "the instances of `{module}` (its summary does not record them)"
                    )),
                    Some(v) => v.first().map(|i| format!("{i} (of `{module}`)")),
                };
            }
            let Some(rules) = &summary.command_rules else {
                out.unrecorded.get_or_insert_with(|| module.clone());
                continue;
            };
            for r in rules {
                let rule = ImportedRule {
                    module: module.clone(),
                    elab: r.elab,
                    scope: r.scope.clone(),
                    template: r
                        .template
                        .as_ref()
                        .map(|t| Arc::new(CommandMacro::of_record(t))),
                };
                match &r.kind {
                    Some(k) => out.by_kind.entry(k.clone()).or_default().push(rule),
                    None => out.any_kind.push(rule),
                }
            }
        }
        out.foreign = [
            out.compute_foreign_rule(false),
            out.compute_foreign_rule(true),
        ];
        out
    }

    /// The rules of the imports that may apply to `kind` now: named for it or for a kind their
    /// producer could not name, global, or scoped in a namespace `active` says is open (the
    /// macro and elaborator attributes are `ScopedEnvExtension`s: `activateScoped` puts a
    /// namespace's scoped entries in force with the parser extension's).
    fn rules_in_force<'a>(
        &'a self,
        kind: &Name,
        active: &'a dyn Fn(&Name) -> bool,
    ) -> impl Iterator<Item = &'a ImportedRule> + 'a {
        self.by_kind
            .get(kind)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .chain(self.any_kind.iter())
            .filter(move |r| match &r.scope {
                SummaryScope::Global => true,
                SummaryScope::Scoped(ns) => active(ns),
            })
    }

    /// Whether an import other than `declaring` adds a rule in force that may apply to `kind`,
    /// or a summary does not say (a kind the port follows by hand for its declaring module,
    /// [`super::ported`]: Lean runs a newer module's macro or elaborator of the kind first,
    /// finding B4 of the S4d review).
    pub(crate) fn may_have_rules_besides(
        &self,
        kind: &Name,
        active: &dyn Fn(&Name) -> bool,
        declaring: &Name,
    ) -> bool {
        self.unrecorded.is_some()
            || self
                .rules_in_force(kind, active)
                .any(|r| r.module != *declaring)
    }

    /// Whether `c` is a structure, inductive type or class a module of the imports outside the
    /// toolchain declares (step S4n, entry 4).
    pub(crate) fn is_user_type(&self, c: &Name) -> bool {
        self.user_types.contains(c)
    }

    /// **An instance of the imports that may match a goal of the toolchain's terms** (step
    /// S4n, entry 4): the first one a module outside the toolchain records in
    /// [`super::summary::ModuleSummary::foreign_instances`] (scoped ones whether or not their
    /// namespace is open: the wide side), or a summary that does not record them.
    pub(crate) fn foreign_instance(&self) -> Option<&str> {
        self.foreign_instance.as_deref()
    }

    /// The first module of the closure outside the toolchain (step S4p, entry 2): its
    /// `attribute [class]` commands are not recorded by the summaries, so a toolchain head of
    /// a section variable's type is not shown no class in its importers (the wide side).
    pub(crate) fn outside_toolchain(&self) -> Option<&Name> {
        self.outside_toolchain.as_ref()
    }

    /// Whether `kind` is a kind a module of the imports outside the toolchain registers (any
    /// category; step S4n, entry 3).
    pub(crate) fn registered_outside_toolchain(&self, kind: &Name) -> bool {
        self.registered_any.contains(kind)
    }

    /// Whether `kind` is a toolchain kind of the categories `tactic` or `conv` (step S4n,
    /// entry 3 (c)).
    pub(crate) fn is_toolchain_tactic_kind(&self, kind: &Name) -> bool {
        self.toolchain_tactic_kinds.contains(kind)
    }

    /// **A rule of the imports on a kind that is not theirs** (step S4n, entry 3): the first
    /// imported macro or elaborator entry whose kind no module outside the toolchain registers,
    /// so it may be a toolchain kind; one whose kind the producer could not name; or a summary
    /// that does not record its rules. Scoped entries count whether or not their namespace is
    /// open (the wide side). With `tactics: false` a toolchain kind of `tactic` or `conv` does
    /// not count. `None`: no such rule. Computed once per import closure.
    ///
    /// **The question every reader asks** (`frontend::plain`'s entry 3 for the decisions E1 to
    /// E4, the text reads of the generated names and the elements of a `mutual` block in
    /// `driver::expansions`) is "may a rule from outside the toolchain act on a TOOLCHAIN
    /// kind?". A kind that is PRIVATE to a module outside the toolchain answers it with no
    /// (step S4w, package 9, fix turn 1): the kind of a `local` syntax is `mkPrivateName env
    /// k`, that is `_private.<module>.0.k` (`Lean/Elab/Syntax.lean`, `elabSyntax`: "if attrKind
    /// matches `local` then stxNodeKind := mkPrivateName …", with or without `(name := …)`),
    /// which no toolchain module declares; a node of it exists only where a macro of that
    /// module makes one. The rules this takes out of the answer: the global `elab_rules` of a
    /// `local elab` (`Lean/Elab/ElabRules.lean`, `elabElab`; real Lean `p9i_le_term`,
    /// `p9i_le_tac`), a global `macro_rules` or `elab_rules` written for a `local syntax`
    /// (`p9i_ls_mr`, `p9i_ls_er`) and the `macro_rules` of a `local binder_predicate`. The rule
    /// stays among the rules of its kind ([`Self::may_have_rules`], [`Self::imported_macro`]),
    /// so a node of the kind still finds it (`p9i_le_cmd`). A kind private to a TOOLCHAIN
    /// module is a toolchain kind and counts as before.
    pub(crate) fn foreign_rule(&self, tactics: bool) -> Option<&str> {
        self.foreign[usize::from(tactics)].as_deref()
    }

    /// Whether `kind` is private to a module of the closure outside the toolchain.
    fn private_outside_toolchain(&self, kind: &Name) -> bool {
        private_module(kind).is_some_and(|m| self.outside.contains(&m))
    }

    /// The planted fault `PrivateKindRulesForeign`: a rule on a kind private to a module
    /// outside the toolchain counts as a rule on a toolchain kind (the form before fix turn 1
    /// of package 9).
    #[cfg(feature = "instrument-faults")]
    pub(crate) fn with_private_kinds_foreign(mut self) -> ImportedRules {
        self.outside.clear();
        self.foreign = [
            self.compute_foreign_rule(false),
            self.compute_foreign_rule(true),
        ];
        self
    }

    fn compute_foreign_rule(&self, tactics: bool) -> Option<String> {
        if let Some(m) = &self.unrecorded {
            return Some(format!(
                "the rules of `{m}` (its summary does not record them)"
            ));
        }
        if let Some(r) = self.any_kind.first() {
            return Some(format!("a rule of `{}` whose kind is not named", r.module));
        }
        let mut kinds: Vec<&Name> = self
            .by_kind
            .keys()
            .filter(|k| {
                !self.registered_any.contains(*k)
                    && !self.private_outside_toolchain(k)
                    && (tactics || !self.toolchain_tactic_kinds.contains(*k))
            })
            .collect();
        kinds.sort();
        kinds.first().map(|k| {
            let module = self
                .by_kind
                .get(*k)
                .and_then(|v| v.first())
                .map(|r| r.module.to_string())
                .unwrap_or_default();
            format!("a rule of `{module}` on `{k}`")
        })
    }

    /// Whether an import adds a rule in force that may apply to `kind`, or a summary does not
    /// say.
    pub(crate) fn may_have_rules(&self, kind: &Name, active: &dyn Fn(&Name) -> bool) -> bool {
        self.unrecorded.is_some() || self.rules_in_force(kind, active).next().is_some()
    }

    /// The macro `expandMacroImpl?` (`Lean/Elab/Util.lean`, about line 160) runs first for a
    /// command of `kind` among the imports' entries in force, when the port can run it: the
    /// template of a `macro` command, which does not answer `unsupportedSyntax` on a command of
    /// its kind, so it is the one whose expansion Lean takes (a template whose use does not
    /// match is not expanded, and the command stays `MacroNotExpanded`).
    ///
    /// Which entry is the newest (`KeyedDeclsAttribute.getEntries` reads the table, newest
    /// first; `Table.insert` puts an entry in front): the global entries of the imports are
    /// inserted in the module order at import (`addImportedFn`, `importGlobals`), and a scoped
    /// entry when its namespace is activated (`ScopedEnvExtension.activateScoped`,
    /// `Lean/ScopedEnvExtension.lean`, lines 305-322: the namespace's entries in their order,
    /// on top of the table), so a scoped entry in force is newer than every global one. Scoped
    /// entries of two namespaces are ordered by the activations, which the port does not
    /// record: that case is named, as are a summary that does not record its rules, a macro
    /// whose kind its producer could not name, and a newest macro without a template
    /// (`macro_rules`, `notation`, a macro written as Lean code, which is user code in force at
    /// the header already).
    pub(crate) fn imported_macro(
        &self,
        kind: &Name,
        active: &dyn Fn(&Name) -> bool,
    ) -> Result<&Arc<CommandMacro>, String> {
        if let Some(module) = &self.unrecorded {
            return Err(format!(
                "the summary of {module} does not record its macros"
            ));
        }
        if let Some(r) = self.any_kind.iter().find(|r| !r.elab) {
            return Err(format!(
                "{} adds a macro of a kind it could not name",
                r.module
            ));
        }
        let in_force: Vec<&ImportedRule> = self
            .by_kind
            .get(kind)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter(|r| !r.elab)
            .filter(|r| match &r.scope {
                SummaryScope::Global => true,
                SummaryScope::Scoped(ns) => active(ns),
            })
            .collect();
        let scoped: Vec<&ImportedRule> = in_force
            .iter()
            .copied()
            .filter(|r| r.scope != SummaryScope::Global)
            .collect();
        let newest = match scoped.split_last() {
            Some((last, rest)) => {
                if let Some(other) = rest.iter().find(|r| r.scope != last.scope) {
                    return Err(format!(
                        "scoped macros of `{kind}` from {} and {} are in force (the order of \
                         their namespaces' activations decides)",
                        other.module, last.module
                    ));
                }
                *last
            }
            None => match in_force.last() {
                Some(r) => *r,
                None => return Err(format!("no imported macro of `{kind}` in force")),
            },
        };
        newest.template.as_ref().ok_or_else(|| {
            format!(
                "the macro of `{kind}` in {} is no template (`macro_rules`, a notation, or Lean \
                 code)",
                newest.module
            )
        })
    }

    /// Whether `kind` is registered by an imported module outside the toolchain.
    pub(crate) fn registered_by_import(&self, kind: &Name) -> Option<&Name> {
        self.registered.get(kind)
    }

    /// The class of a command of `kind` that the file did not register and no handler takes
    /// (design M2, classes 1 to 3).
    pub(crate) fn classify(&self, kind: &Name, active: &dyn Fn(&Name) -> bool) -> ImportedClass {
        if let Some(module) = &self.unrecorded {
            return ImportedClass::Unknown(format!(
                "the summary of {module} does not record its macros and elaborators"
            ));
        }
        let (mut macros, mut elabs) = (false, false);
        for r in self.rules_in_force(kind, active) {
            if r.elab {
                elabs = true;
            } else {
                macros = true;
            }
        }
        // `elabCommand`: the macros first, the newest first, then the elaborators.
        if macros {
            return ImportedClass::Macro;
        }
        let toolchain = toolchain_kinds().get(kind);
        if self.registered.contains_key(kind) {
            return if elabs {
                ImportedClass::Elab
            } else {
                ImportedClass::NoElaborator
            };
        }
        if toolchain.is_some() || self.toolchain_registered.contains(kind) {
            return if elabs {
                // An import's elaborator runs before the toolchain's (the newest first).
                ImportedClass::Elab
            } else {
                ImportedClass::Toolchain
            };
        }
        ImportedClass::Unknown(format!(
            "no module in the import closure registers `{kind}`"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The private prefix names the declaring module (`mkPrivateName`).
    #[test]
    fn the_module_of_a_private_kind() {
        let module = Name::dotted("My.Mod");
        let private = crate::env::mk_private_name(&module, &Name::dotted("ZzN.termZz"));
        assert_eq!(private_module(&private), Some(module));
        assert_eq!(private_module(&Name::dotted("ZzN.termZz")), None);
        assert_eq!(private_module(&Name::mk_simple("_private")), None);
        // No module between the header and the mark, and a mark that is not 0.
        let header = Name::mk_simple("_private");
        assert_eq!(
            private_module(&Name::mk_str(&Name::mk_num(&header, 0), "k")),
            None
        );
        let marked = Name::mk_num(&Name::mk_str(&header, "M"), 1);
        assert_eq!(private_module(&Name::mk_str(&marked, "k")), None);
    }

    /// Fix turn 1 of package 9 (F-2): a rule of an import on a kind private to a module of
    /// the closure outside the toolchain is no rule on a toolchain kind; the same rule on a
    /// public kind nobody registers, or on a kind private to a module that is not one of
    /// them (a toolchain module's private kind is a toolchain kind), still is.
    #[test]
    fn a_rule_on_a_private_kind_of_its_module_is_no_foreign_rule() {
        let module = Name::dotted("My.Mod");
        let rules_on = |kind: Name| {
            let mut rules = ImportedRules::default();
            rules.outside.insert(module.clone());
            rules.by_kind.entry(kind).or_default().push(ImportedRule {
                module: module.clone(),
                elab: true,
                scope: SummaryScope::Global,
                template: None,
            });
            [
                rules.compute_foreign_rule(false),
                rules.compute_foreign_rule(true),
            ]
        };
        let own = crate::env::mk_private_name(&module, &Name::dotted("termZz"));
        assert_eq!(rules_on(own), [None, None]);
        assert!(rules_on(Name::dotted("termZz")).iter().all(Option::is_some));
        let lean = Name::dotted("Lean.Elab.Syntax");
        let toolchain = crate::env::mk_private_name(&lean, &Name::dotted("termZz"));
        assert!(rules_on(toolchain).iter().all(Option::is_some));
    }

    #[test]
    fn cmdkinds_data_reads() {
        let lines = CORE_CMDKINDS.lines().count();
        assert_eq!(toolchain_kinds().len(), lines);
        assert!(crate::grammar::embedded::MANIFEST.contains("cmdkinds 188 kinds"));
        assert_eq!(lines, 188);
        let macros: usize = toolchain_kinds().values().map(|k| k.macros).sum();
        let elabs: usize = toolchain_kinds().values().map(|k| k.elabs).sum();
        assert_eq!((macros, elabs), (66, 111));
        let check = toolchain_kinds().get(&Name::dotted("Lean.Parser.Command.check"));
        assert_eq!(check.map(|k| k.elabs), Some(1));
    }

    /// Every command kind of the toolchain's parser records (global and scoped, the node kind as
    /// parsed) has a record in `data/core.cmdkinds.jsonl` (step S4f, entry 1 (a): the dump keyed
    /// `macro (name := _root_.X)` by its declaration, not by the kind `elabCommand` looks up,
    /// and missed the scoped kinds).
    #[test]
    fn every_toolchain_command_kind_has_a_record() {
        let toolchain =
            crate::frontend::toolchain::Toolchain::shipped().expect("the shipped toolchain builds");
        let mut missing = Vec::new();
        let mut seen = 0usize;
        for m in toolchain.graph().modules() {
            let Some(summary) = toolchain.summary(&m.module) else {
                continue;
            };
            for p in &summary.parsers {
                if p.cat.eq_str("command") {
                    seen += 1;
                    let kind = p.kind.clone().unwrap_or_else(|| p.decl.clone());
                    if !toolchain_kinds().contains_key(&kind) {
                        missing.push(kind);
                    }
                }
            }
        }
        assert!(seen > 100, "{seen} command parsers");
        assert!(
            missing.is_empty(),
            "command kinds without a record: {missing:?}"
        );
        let sym = Name::dotted("Lean.Meta.Sym.Simp._root_.Lean.Parser.Command.registerSymSimpAttr");
        assert_eq!(toolchain_kinds().get(&sym).map(|k| k.macros), Some(1));
    }
}
