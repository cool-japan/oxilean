//! **What the port computes from text against what Lean runs compiled** (step S4h, S-U0 of the
//! W11 user-code decision, finding A11).
//!
//! Where the port evaluates a user's definition from its text, Lean evaluates the compiled
//! constant: `mkParserOfConstantUnsafe` (`Lean/Parser/Extension.lean`, lines 268-290), reached
//! from `compileParserDescrCore.visit` (`ParserDescr.parser n`, lines 312-313) at the `syntax`
//! command and again in every importer through `mkLazyImportedParser` (lines 371 and 398), and
//! `evalConstCheck` of a parser attribute's constant. The places where the port computes the
//! value of a user constant from text are all reached through a command handler
//! ([`crate::command`]), with the handler's environment ([`crate::command::CommandEnv`]):
//!
//! * `command::pdef::decl::classify_definition`: a `ParserDescr` / `TrailingParserDescr`
//!   value (`command::pdef::descr_val`), a `Parser` / `TrailingParser` definition
//!   (`command::pdef::elab`), a scalar (`Nat`, `String`, `Name`, `Bool`) and a character
//!   mapping (`mkMapping`), stored as [`crate::command::ConstValue`];
//! * the `syntax`, `notation`, `macro`, `elab` commands and the parser attributes, which name
//!   such constants and register their values (`command::syntax_cmd`, `command::pdef::attr`).
//!
//! The values of `register_option` / `register_linter_set` (`frontend::toolchain_macros`) and
//! the data arguments of the closed-set initializers ([`super::initializers`]) are literals or
//! code by entry 1 of the step (an identifier outside the toolchain is code there).
//!
//! **The premise** (named here and in the crate documentation): the compiled code of a
//! definition computes the value its text denotes. Lean lets the compiled code differ from the
//! text through three hatches ([`TextEvalHatch`]): `@[implemented_by g]`
//! (`Lean/Compiler/ImplementedByAttr.lean`), `@[extern]` (`Lean/Compiler/ExternAttr.lean`),
//! both parametric attributes that `attribute [...] c` may give after the definition in the
//! same module only (`Lean/Attributes.lean`, line 327: "because it is in an imported module"),
//! and a `@[csimp]` lemma `@f = @g` (`Lean/Compiler/CSimpAttr.lean`), given in any module, also
//! after the fact by `attribute [csimp] thm`, for any constant `f` (the toolchain's included):
//! code compiled after it calls `g` for `f`.
//!
//! **The rule**: every name a command handler asks its environment about while it runs (the
//! constants it resolves and unfolds, at any depth, the toolchain's and the user's alike) is
//! recorded by [`RecordingEnv`] (not one that is asked only because Lean may have generated it:
//! [`CommandEnv::without_reading`]); with the names each text-evaluated constant of the file or of
//! an import read in turn ([`super::summary::SummaryTextDeps`]), they are checked against the
//! hatches in force (the import closure's and the file's so far, the command's own included):
//! a hit is the gap [`super::StateGapCause::TextEvaluationDiffers`] when the command declares
//! a text-evaluated constant, registers a parser, a category or an alias, or adds a command
//! macro written as code. A hatch's constant is matched by the components of the name as
//! written ([`SummaryTextHatch::applies_to`]): a superset of Lean's resolution. A `csimp` lemma
//! whose left side the port does not read as `@f` / `f` (or `attribute [csimp] thm`, whose
//! type the port does not have) hatches every constant.
//!
//! A definition the evaluator cannot read as a term it knows is a named gap already, never a
//! guessed value: `partial` (`command::pdef::decl`, the `partial` modifier; an `unsafe`
//! definition is read, since every form the evaluator reads compiles to its text's value, see
//! `command::pdef::decl::classify_definition`, but for an `unsafe` `ParserDescr`, a gap there
//! for what the kernel says to an item that names it),
//! `opaque`, `theorem`, `axiom` (not read as definitions: no value), a `match`, an `if` or any
//! term outside the evaluator's closed set (`command::pdef::elab`: "not implemented", and
//! `command::pdef::descr_val`, which stops at any form other than a constructor application).

use super::summary::{SummaryTextHatch, TextEvalDiff, TextEvalHatch};
#[cfg(feature = "instrument-faults")]
use super::usercode::planted;
use crate::command::env::{AliasInfo, CategoryInfo, InScope, ScopeStep};
use crate::command::outcome::HandlerResult;
use crate::command::pdef::ConstInfo;
use crate::command::CommandEnv;
use crate::env::context::Visibility;
use crate::env::Declarations;
use crate::name::Name;
use crate::parser::{OpenDecl, ParserConstType, ParserResolution};
use crate::syntax::Syntax;
use std::cell::RefCell;
use std::sync::Arc;

/// The names a handler asked about, in order.
pub(crate) type NameLog = RefCell<Vec<Name>>;

fn note(log: &NameLog, name: &Name) {
    if let Ok(mut l) = log.try_borrow_mut() {
        l.push(name.clone());
    }
}

/// [`Declarations`] that records every name asked about or returned.
struct RecordingDecls<'a> {
    inner: &'a dyn Declarations,
    log: &'a NameLog,
}

impl Declarations for RecordingDecls<'_> {
    fn contains(&self, name: &Name) -> bool {
        note(self.log, name);
        self.inner.contains(name)
    }

    fn contains_decl(&self, name: &Name) -> bool {
        note(self.log, name);
        self.inner.contains_decl(name)
    }

    fn is_protected(&self, name: &Name) -> bool {
        self.inner.is_protected(name)
    }

    fn aliases(&self, alias: &Name, skip_protected: bool) -> Vec<Name> {
        let found = self.inner.aliases(alias, skip_protected);
        for n in &found {
            note(self.log, n);
        }
        found
    }

    fn private_candidates(&self, name: &Name) -> Vec<Name> {
        self.inner.private_candidates(name)
    }

    fn rev_aliases(&self, target: &Name) -> Vec<Name> {
        self.inner.rev_aliases(target)
    }

    fn is_lower_bound(&self) -> bool {
        self.inner.is_lower_bound()
    }

    fn note_absent(&self, name: &Name, site: crate::env::generated::AbsentSite) {
        self.inner.note_absent(name, site);
    }

    fn contains_imported(&self, name: &Name) -> bool {
        self.inner.contains_imported(name)
    }

    fn note_redeclared(&self, name: &Name, held: &Name, site: crate::env::generated::AbsentSite) {
        self.inner.note_redeclared(name, held, site);
    }
}

/// **A [`CommandEnv`] that records every constant a handler asks about** (the names given to
/// `const_info`, `parser_const_type`, `contains`, the declarations' lookups, and the parser
/// constants resolution returns), answering everything as the environment it wraps; what is asked
/// [aside](CommandEnv::without_reading) is not recorded.
pub(crate) struct RecordingEnv<'a> {
    inner: &'a dyn CommandEnv,
    log: &'a NameLog,
    decls: Option<RecordingDecls<'a>>,
}

impl<'a> RecordingEnv<'a> {
    /// Wraps `inner`, recording into `log`.
    pub(crate) fn new(inner: &'a dyn CommandEnv, log: &'a NameLog) -> RecordingEnv<'a> {
        RecordingEnv {
            inner,
            log,
            decls: inner
                .declarations()
                .map(|d| RecordingDecls { inner: d, log }),
        }
    }
}

impl CommandEnv for RecordingEnv<'_> {
    fn main_module(&self) -> &Name {
        self.inner.main_module()
    }

    fn curr_namespace(&self) -> &Name {
        self.inner.curr_namespace()
    }

    fn open_decls(&self) -> Arc<[OpenDecl]> {
        self.inner.open_decls()
    }

    fn resolve_parser_name_in(
        &self,
        curr_namespace: &Name,
        open_decls: &[OpenDecl],
        ident: &Syntax,
    ) -> Vec<ParserResolution> {
        let found = self
            .inner
            .resolve_parser_name_in(curr_namespace, open_decls, ident);
        for r in &found {
            if let ParserResolution::Parser { decl_name, .. } = r {
                note(self.log, decl_name);
            }
        }
        found
    }

    fn resolve_parser_name(&self, ident: &Syntax) -> Vec<ParserResolution> {
        self.resolve_parser_name_in(self.curr_namespace(), &self.open_decls(), ident)
    }

    fn parser_const_type(&self, name: &Name) -> Option<ParserConstType> {
        note(self.log, name);
        self.inner.parser_const_type(name)
    }

    fn scope_after_prefixes(&self, prefixes: &[Syntax]) -> HandlerResult<InScope> {
        self.inner.scope_after_prefixes(prefixes)
    }

    fn scope_after_steps(&self, steps: &[ScopeStep]) -> HandlerResult<InScope> {
        self.inner.scope_after_steps(steps)
    }

    fn alias_info(&self, alias: &Name) -> Option<AliasInfo> {
        let info = self.inner.alias_info(alias);
        if let Some(i) = &info {
            note(self.log, &i.decl_name);
        }
        info
    }

    fn category(&self, cat: &Name) -> Option<CategoryInfo> {
        self.inner.category(cat)
    }

    fn contains(&self, name: &Name) -> bool {
        note(self.log, name);
        self.inner.contains(name)
    }

    fn contains_new_name(&self, name: &Name) -> bool {
        self.inner.contains_new_name(name)
    }

    fn declarations(&self) -> Option<&dyn Declarations> {
        self.decls.as_ref().map(|d| d as &dyn Declarations)
    }

    fn const_info(&self, name: &Name) -> Option<ConstInfo> {
        note(self.log, name);
        self.inner.const_info(name)
    }

    fn section_variables(&self) -> Option<bool> {
        self.inner.section_variables()
    }

    fn section_variable_may_be(&self, name: &Name) -> bool {
        self.inner.section_variable_may_be(name)
    }

    fn mutual_locals(&self) -> Option<Arc<[(Name, Name)]>> {
        self.inner.mutual_locals()
    }

    /// What `ask` asks about is taken out of the record again.
    fn without_reading(&self, ask: &mut dyn FnMut()) {
        let before = self.log.try_borrow().map(|l| l.len());
        self.inner.without_reading(ask);
        if let (Ok(n), Ok(mut l)) = (before, self.log.try_borrow_mut()) {
            l.truncate(n);
        }
    }

    fn category_needs_public_import(&self, cat: &Name) -> bool {
        self.inner.category_needs_public_import(cat)
    }

    fn infers_public(&self, visibility: Visibility) -> bool {
        self.inner.infers_public(visibility)
    }

    fn parser_runtime_only(&self, parser: &Name) -> bool {
        self.inner.parser_runtime_only(parser)
    }

    fn has_module(&self, module: &Name) -> Option<bool> {
        self.inner.has_module(module)
    }

    #[cfg(feature = "instrument-faults")]
    fn fault(&self) -> Option<crate::command::CommandFault> {
        self.inner.fault()
    }
}

/// The attribute of an `attrInstance` when it is a hatch.
fn hatch_of_attr_instance(inst: &Syntax) -> Option<TextEvalHatch> {
    let attr = inst.get_arg(1);
    if attr.is_of_kind(&Name::dotted("Lean.Parser.Attr.extern")) {
        return Some(TextEvalHatch::Extern);
    }
    if attr.is_of_kind(&Name::dotted("Lean.Parser.Attr.simple")) {
        // `Lean.Parser.Attr.simple`: `ident (priority <|> ident)?`; attribute names are looked
        // up as written (`getBuiltinAttributeImpl`, `Lean/Attributes.lean`).
        let id = attr.get_arg(0).get_id().erase_macro_scopes();
        if id == Name::mk_simple("implemented_by") {
            return Some(TextEvalHatch::ImplementedBy);
        }
        if id == Name::mk_simple("csimp") {
            return Some(TextEvalHatch::Csimp);
        }
    }
    None
}

/// The hatches among the attributes of a command: those the text gives to a constant the command
/// names (in its own modifiers, in the list of an `attribute` command), and those that stand
/// elsewhere (step S4w, part B, entry S4w-43).
fn collect_hatches(stx: &Syntax) -> (Vec<TextEvalHatch>, Vec<TextEvalHatch>) {
    let attribute = stx.is_of_kind(&Name::dotted("Lean.Parser.Command.attribute"));
    let own = if attribute { 2 } else { 0 };
    let named = attribute || decl_body(stx).is_some();
    let list = |parent: &Syntax, index: usize| named && index == own && std::ptr::eq(parent, stx);
    let (mut given, mut elsewhere) = (Vec::new(), Vec::new());
    for (a, is_given) in super::attr_place::instances(stx, &list) {
        #[cfg(feature = "instrument-faults")]
        let is_given = is_given || (named && planted::is(planted::Fault::AttributesBelowNotAsked));
        if let Some(h) = hatch_of_attr_instance(a) {
            if is_given {
                given.push(h);
            } else {
                elsewhere.push(h);
            }
        }
    }
    (given, elsewhere)
}

/// The part of a declaration-shaped command after its `declModifiers`: `declaration`'s
/// `theorem` / `definition` / …, or the `group` of a command macro of the same shape (Mathlib's
/// `lemma`: `declModifiers group("lemma" declId declSig declVal)`), when the command is one.
fn decl_body(stx: &Syntax) -> Option<&Syntax> {
    stx.get_arg(0)
        .is_of_kind(&Name::dotted("Lean.Parser.Command.declModifiers"))
        .then(|| stx.get_arg(1))
}

/// The child of `body` of the kind `kind`.
fn child_of_kind<'s>(body: &'s Syntax, kind: &str) -> Option<&'s Syntax> {
    let kind = Name::dotted(kind);
    body.get_args().iter().find(|a| a.is_of_kind(&kind))
}

/// The head constant of the left side of a `csimp` lemma's statement `@f = @g` / `f = g`
/// (`isConstantReplacement?`, `Lean/Compiler/CSimpAttr.lean`, lines 62-71), as written.
fn csimp_lhs(stx: &Syntax) -> Option<Name> {
    let sig = child_of_kind(decl_body(stx)?, "Lean.Parser.Command.declSig")?;
    let ty = sig.get_arg(1).get_arg(1);
    if !ty.is_of_kind(&Name::mk_simple("term_=_")) {
        return None;
    }
    let mut lhs = ty.get_arg(0);
    // `@f` (`Term.explicit`: `"@" term`) and `(f)` (`Term.paren`: `"(" term ")"`).
    while lhs.is_of_kind(&Name::dotted("Lean.Parser.Term.explicit"))
        || lhs.is_of_kind(&Name::dotted("Lean.Parser.Term.paren"))
    {
        lhs = lhs.get_arg(1);
    }
    lhs.is_ident().then(|| lhs.get_id().clone())
}

/// The names a declaration-shaped command declares, as written.
fn declared(stx: &Syntax) -> Vec<Name> {
    if stx.is_of_kind(&Name::dotted("Lean.Parser.Command.declaration")) {
        return crate::env::context::declared_names(stx)
            .into_iter()
            .map(|d| d.name)
            .filter(|n| !n.is_anonymous())
            .collect();
    }
    // A command of a declaration's shape (Mathlib's `lemma`) with an identifier in the place of
    // its `declId` node names nothing here: its hatch then stands for any constant (the wide
    // side, `hatches_of`).
    decl_body(stx)
        .and_then(|b| child_of_kind(b, "Lean.Parser.Command.declId"))
        .map(|id| id.get_arg(0))
        .filter(|id| id.is_ident())
        .map(|id| vec![id.get_id().clone()])
        .unwrap_or_default()
}

/// **The hatches a command declares** (its attribute instances `implemented_by`, `extern`,
/// `csimp`, at any depth): on a declaration (or a command of its shape, Mathlib's `lemma`), the
/// declared constant (for `csimp`, the left side of the statement, also when the attribute is
/// given through another attribute's `attr :=`); in `attribute [...] c₁ c₂`, the constants named (for `csimp`, any constant: the
/// port does not have the lemma's statement); anywhere else (a `let rec`, a `where` function, a
/// macro's text), any constant.
pub(crate) fn hatches_of(stx: &Syntax) -> Vec<SummaryTextHatch> {
    let (kinds, elsewhere) = collect_hatches(stx);
    let mut out = Vec::new();
    let mut push = |h: SummaryTextHatch| {
        if !out.contains(&h) {
            out.push(h);
        }
    };
    if decl_body(stx).is_some() {
        let declared = declared(stx);
        for hatch in kinds {
            match hatch {
                TextEvalHatch::Csimp => push(SummaryTextHatch {
                    target: csimp_lhs(stx),
                    hatch,
                }),
                _ if declared.is_empty() => push(SummaryTextHatch {
                    target: None,
                    hatch,
                }),
                _ => {
                    for d in &declared {
                        push(SummaryTextHatch {
                            target: Some(d.clone()),
                            hatch,
                        });
                    }
                }
            }
        }
    } else if stx.is_of_kind(&Name::dotted("Lean.Parser.Command.attribute")) {
        // `"attribute " "[" sepBy1 (eraseAttr <|> attrInstance) ", " "]" many1 ident`.
        let targets: Vec<Name> = stx
            .get_arg(4)
            .get_args()
            .iter()
            .filter(|t| t.is_ident())
            .map(|t| t.get_id().clone())
            .collect();
        for hatch in kinds {
            if hatch == TextEvalHatch::Csimp || targets.is_empty() {
                push(SummaryTextHatch {
                    target: None,
                    hatch,
                });
            } else {
                for t in &targets {
                    push(SummaryTextHatch {
                        target: Some(t.clone()),
                        hatch,
                    });
                }
            }
        }
    }
    for hatch in elsewhere {
        push(SummaryTextHatch {
            target: None,
            hatch,
        });
    }
    out
}

/// The first of `names` (each with what it read in turn, `deps_of`) under one of `hatches`.
pub(crate) fn first_hit<'h>(
    names: &[Name],
    deps_of: &dyn Fn(&Name) -> Option<Arc<[Name]>>,
    hatches: &[&'h SummaryTextHatch],
) -> Option<(Name, &'h SummaryTextHatch)> {
    if hatches.is_empty() {
        return None;
    }
    let hit = |n: &Name| hatches.iter().find(|h| h.applies_to(n)).copied();
    for n in names {
        if let Some(h) = hit(n) {
            return Some((n.clone(), h));
        }
        if let Some(deps) = deps_of(n) {
            for d in deps.iter() {
                if let Some(h) = hit(d) {
                    return Some((d.clone(), h));
                }
            }
        }
    }
    None
}

/// The difference [`first_hit`] found for the value of `constant`.
pub(crate) fn diff(constant: &Name, through: Name, hatch: &SummaryTextHatch) -> TextEvalDiff {
    TextEvalDiff {
        constant: constant.clone(),
        through,
        hatch: hatch.clone(),
    }
}
