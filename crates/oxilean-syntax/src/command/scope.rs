//! **A command elaborated in another scope** (task 4.3): the environment of the command that
//! `with_weak_namespace` (`scoped[NS]`) or `… in` wraps.
//!
//! * `withWeakNamespace ns m` (Mathlib, `Mathlib/Util/WithWeakNamespace.lean`, lines 29-45):
//!   the current namespace becomes `resolveNamespace old ns` for the elaboration of the
//!   command; nothing is activated, nothing is opened. Every reader of the current namespace
//!   sees it: the kind name and the declaration name of `elabSyntax`, the uniqueness suffix of
//!   `mkUnusedBaseName`, the namespace of a `scoped` registration (`ScopedEnvExtension.add`),
//!   parser-name resolution.
//! * `C₁ in C₂` (`expandInCmd`, `Lean/Elab/BuiltinCommand.lean`, lines 555-566): `section C₁
//!   end_local_scope 1 C₂ end`. `C₂` is elaborated in the scope `section` and `C₁` leave: the
//!   open declarations of `open …` (all forms, `open X (y)` included: at elaboration time it adds
//!   an explicit declaration even though at parse time it activates nothing), the options of
//!   `set_option`. [`tracker_scope`] computes that scope with the context tracker
//!   ([`crate::env::context::ContextTracker`]), so the scope commands are ported once.
//!
//! What survives the `in` is the business of the caller's state: `end` pops the section, so the
//! activations and open declarations of `C₁` are gone; a `scoped` entry stays in the extension's
//! scoped entries and in every state of the stack whose active namespaces hold its namespace
//! (`ScopedEnvExtension.addEntryFn`, `Lean/ScopedEnvExtension.lean`), so after the `end` it is in
//! force exactly when its namespace is active in the enclosing scope; a `local` entry is added to
//! the section's state and, because `end_local_scope 1` cleared the section's `delimitsLocal`,
//! to the enclosing scope's state too (`stateStackModify`), where it lives until that scope ends
//! (checked against real Lean: `tests/fixtures/command/in_scope_cases.lean`).

use super::env::{AliasInfo, CategoryInfo, CommandEnv, InScope, ScopeStep};
use super::outcome::HandlerResult;
use super::pdef::vars::{declares_variables, ScopeVars};
use crate::env::context::ContextTracker;
use crate::name::Name;
use crate::parser::{OpenDecl, ParserResolution};
use crate::syntax::Syntax;
use std::sync::{Arc, OnceLock};

/// **An environment in another scope**: the base environment's constants, categories, aliases
/// and declarations, with another current namespace and other open declarations.
pub struct ScopeEnv<'a> {
    base: &'a dyn CommandEnv,
    curr_namespace: Name,
    open_decls: Arc<[OpenDecl]>,
    /// The steps that led here from the base's scope (outermost first): the prefixes of
    /// `… in`, or the `with_weak_namespace`.
    steps: Vec<ScopeStep>,
}

impl<'a> ScopeEnv<'a> {
    /// `withWeakNamespace ns`: the base with the current namespace `ns` (already resolved).
    pub fn weak_namespace(base: &'a dyn CommandEnv, ns: Name) -> ScopeEnv<'a> {
        ScopeEnv {
            base,
            open_decls: base.open_decls(),
            steps: vec![ScopeStep::Weak(ns.clone())],
            curr_namespace: ns,
        }
    }

    /// The scope after the prefixes `prefixes` of `… in`, in which `scope` was computed.
    pub fn in_prefixes(
        base: &'a dyn CommandEnv,
        prefixes: Vec<Syntax>,
        scope: InScope,
    ) -> ScopeEnv<'a> {
        ScopeEnv {
            base,
            curr_namespace: scope.curr_namespace,
            open_decls: scope.open_decls,
            steps: prefixes.into_iter().map(ScopeStep::Prefix).collect(),
        }
    }
}

impl CommandEnv for ScopeEnv<'_> {
    fn main_module(&self) -> &Name {
        self.base.main_module()
    }

    fn curr_namespace(&self) -> &Name {
        &self.curr_namespace
    }

    fn open_decls(&self) -> Arc<[OpenDecl]> {
        self.open_decls.clone()
    }

    fn resolve_parser_name_in(
        &self,
        curr_namespace: &Name,
        open_decls: &[OpenDecl],
        ident: &Syntax,
    ) -> Vec<ParserResolution> {
        self.base
            .resolve_parser_name_in(curr_namespace, open_decls, ident)
    }

    /// The base's scope after this environment's steps and then `steps`. For a
    /// `with_weak_namespace` followed by `… in` (task 4.4, C-q) the base's elaborator of scope
    /// commands makes the namespace weak before it elaborates the prefixes (`expandInCmd`'s
    /// `section C₁` then sees the weak namespace, `Lean/Elab/BuiltinCommand.lean`, lines
    /// 555-566, inside `withWeakNamespace`, `Mathlib/Util/WithWeakNamespace.lean`, line 36).
    fn scope_after_steps(&self, steps: &[ScopeStep]) -> HandlerResult<InScope> {
        let mut all = self.steps.clone();
        all.extend(steps.iter().cloned());
        self.base.scope_after_steps(&all)
    }

    fn without_reading(&self, ask: &mut dyn FnMut()) {
        self.base.without_reading(ask);
    }

    fn alias_info(&self, alias: &Name) -> Option<AliasInfo> {
        self.base.alias_info(alias)
    }

    fn category(&self, cat: &Name) -> Option<CategoryInfo> {
        self.base.category(cat)
    }

    fn contains(&self, name: &Name) -> bool {
        self.base.contains(name)
    }

    fn contains_new_name(&self, name: &Name) -> bool {
        self.base.contains_new_name(name)
    }

    fn declarations(&self) -> Option<&dyn crate::env::Declarations> {
        self.base.declarations()
    }

    fn const_info(&self, name: &Name) -> Option<super::pdef::ConstInfo> {
        self.base.const_info(name)
    }

    /// The base's section variables, and those of a `variable` among the prefixes of `… in`
    /// (`expandInCmd`: the prefixes are elaborated in the section the command is elaborated
    /// in).
    fn section_variables(&self) -> Option<bool> {
        let base = self.base.section_variables()?;
        Some(
            base || self.steps.iter().any(|s| match s {
                ScopeStep::Prefix(p) => declares_variables(p),
                ScopeStep::Weak(_) => false,
            }),
        )
    }

    /// One of the base's, or of a `variable` among the prefixes of `… in`.
    fn section_variable_may_be(&self, name: &Name) -> bool {
        self.base.section_variable_may_be(name)
            || self.steps.iter().any(|s| match s {
                ScopeStep::Prefix(p) => ScopeVars::of_command(p).may_name(name),
                ScopeStep::Weak(_) => false,
            })
    }

    fn mutual_locals(&self) -> Option<Arc<[(Name, Name)]>> {
        self.base.mutual_locals()
    }

    #[cfg(feature = "instrument-faults")]
    fn fault(&self) -> Option<super::CommandFault> {
        self.base.fault()
    }

    fn category_needs_public_import(&self, cat: &Name) -> bool {
        self.base.category_needs_public_import(cat)
    }

    /// The scope of `… in` and `with_weak_namespace` inherits `isPublic` (`addScope`,
    /// `Lean/Elab/BuiltinCommand.lean`, line 56).
    fn infers_public(&self, visibility: crate::env::context::Visibility) -> bool {
        self.base.infers_public(visibility)
    }

    fn parser_runtime_only(&self, parser: &Name) -> bool {
        self.base.parser_runtime_only(parser)
    }
}

/// The tree of an anonymous `section` (`Lean.Parser.Command.section`: `sectionHeader`,
/// `"section"`, `optional ident`), the first command of `expandInCmd`'s expansion.
fn anonymous_section() -> &'static Syntax {
    static CELL: OnceLock<Syntax> = OnceLock::new();
    CELL.get_or_init(|| {
        Syntax::mk_node(
            Name::dotted("Lean.Parser.Command.section"),
            vec![
                Syntax::mk_node(
                    Name::dotted("Lean.Parser.Command.sectionHeader"),
                    vec![Syntax::mk_null_node(Vec::new()); 4],
                ),
                Syntax::mk_atom("section"),
                Syntax::mk_null_node(Vec::new()),
            ],
        )
    })
}

/// **The scope after the prefixes of `… in`**, computed with a copy of the context tracker of
/// the command: for each prefix `C₁` (outermost first) an anonymous `section` and `C₁` are
/// elaborated (`end_local_scope 1` changes only how local entries are delimited, not the scope).
pub fn tracker_scope(tracker: &ContextTracker, prefixes: &[Syntax]) -> InScope {
    let steps: Vec<ScopeStep> = prefixes.iter().cloned().map(ScopeStep::Prefix).collect();
    tracker_scope_steps(tracker, &steps)
}

/// **The scope after a list of steps** ([`ScopeStep`]), computed with a copy of the context
/// tracker: a prefix elaborates an anonymous `section` and `C₁`; a weak namespace is
/// [`ContextTracker::enter_weak_namespace`] (the namespace stays weak for the steps after it,
/// which is what Lean does inside `withWeakNamespace`).
pub fn tracker_scope_steps(tracker: &ContextTracker, steps: &[ScopeStep]) -> InScope {
    let mut t = tracker.clone();
    for step in steps {
        match step {
            ScopeStep::Prefix(prefix) => {
                t.elaborate(anonymous_section());
                t.elaborate(prefix);
            }
            ScopeStep::Weak(ns) => t.enter_weak_namespace(ns),
        }
    }
    InScope {
        curr_namespace: t.curr_namespace().clone(),
        open_decls: t.open_decls().clone(),
        options: t.options().clone(),
    }
}
