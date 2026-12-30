//! **What the text of a declaration says about Lean refusing it** (step S4w, part B, entries
//! S4w-104 to S4w-106 and S4w-108, and S4w-51 in part): the port enters every declaration it reads, Lean only
//! the ones it accepts. Three of Lean's refusals can be read from the text:
//!
//! | Lean | read here |
//! |---|---|
//! | `mkDeclName` (`Lean/Elab/DeclModifiers.lean:266-289`): "protected declarations must be in a namespace" | `protected` with a name of one component where no namespace is open, or below `_root_` alone. A name with macro scopes has more components: accepted. |
//! | `expandDeclId` (`:317-345`): the universe name is declared | a name of `.{u, ..}` written twice, or one of a `universe` command in force (S4w-106) |
//! | the same, behind `runTermElabM` (`Lean/Elab/Command.lean:1067-1091`), which elaborates the binders of every `variable` in force again before each declaration, and `elabLevel` (`Lean/Elab/Level.lean:78-85`), which declares an unknown name it meets there | a name of `.{u, ..}` that such a binder writes at a level ([`ScopeLevels`], S4w-108) |
//! | `sortDeclLevelParams` (`Lean/Elab/DeclUtil.lean:79-88`), asked for every definition, axiom and type: "unused universe parameter" | a name of `.{u, ..}` without a use ([`uses_universe`]) in the declaration, for a block in no element (`Lean/Elab/MutualDef.lean:1440-1445`, `Lean/Elab/MutualInductive.lean:1507-1509`) |
//!
//! `elabInitialize` (`Lean/Elab/Declaration.lean:360-387`) takes no `protected`,
//! `noncomputable`, `partial` or `nonrec` ("unexpected modifiers"), in any namespace.
//!
//! Such a declaration is a NAMED GAP at its command
//! ([`crate::env::generated::DoubtRule::RefusedHeader`]): what follows from the constant Lean
//! lacks is not claimed. A file Lean accepts has none of the first two and no such
//! `initialize`; the third costs a declaration whose level the text shows only where Lean may
//! drop it (it keeps the one of `(1 : Type u)`, not the one of `(c : Type u)`) or in a macro's
//! own syntax, and a theorem without a use: reported, its name stands (`Elab.async`). A theorem
//! that stands alone and names it only in its
//! proof is refused behind the point where its name stands (`Lean/Elab/MutualDef.lean:1291-1298`;
//! real Lean: `p11_refused_universe_theorem`), so its proof counts here.
//! NOT read: a level that is written where Lean keeps levels and is lost all the same, and the
//! refusals no text shows.
//!
//! **The names a `variable` declares by itself** (S4w-108): `variable {β : Type u}` declares `u`
//! for every declaration of its scope, used or not, and `def f.{u}` behind it is refused. Every
//! level of the binders counts, also one the elaborated term drops: it is declared where it is
//! elaborated. Not a tactic block: `runTactic` runs without auto-bound names
//! (`Lean/Elab/SyntheticMVars.lean:497`), and the tactic of a binder is only quoted. The options
//! `autoImplicit` and `relaxedAutoImplicit` ([`auto_bound`]) count as they stand at the
//! DECLARATION: a `variable` that Lean refuses because of them stays in force, and where they are
//! off at the declaration the binders declare nothing (their errors are dropped there). What a
//! macro or elaborator from outside the toolchain makes of the binders the
//! text does not show: every identifier counts then but the binders' own names, and the names
//! `u_1`, `u_2`, .. that `Term.levelMVarToParam` makes (Mathlib's `Type*`). A template declares
//! no name of its own (a name with macro scopes is not declared by itself), but for one written
//! with `hygiene` off: a level in it is a named gap where it is defined.
//!
//! Planted fault: `FrontendFault::RefusedHeaderUnchecked`.

use super::decls::{declared_names, full_declared_name, level_names, leveled, DeclaredName};
use super::{ContextTracker, TextRead};
use crate::command::pdef::vars::declares_variables;
use crate::env::generated::{AbsentSite, DoubtHit, DoubtRule};
use crate::name::{is_sub_script_alnum, Name, NameView};
use crate::parser::Options;
use crate::syntax::Syntax;
use std::collections::BTreeSet;
use std::sync::OnceLock;

/// Which identifiers of a text [`written_levels`] takes for universe names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Taken {
    /// Those at a level the elaborated term keeps: not in the type of `(e : T)` and of `show T`,
    /// a proof, a default value or a termination hint.
    Kept,
    /// Those at a level that is elaborated outside of a tactic block.
    Elaborated,
    /// Every identifier outside of a tactic block but the names a binder binds: a macro can put
    /// it at a level.
    Any,
}

/// The names of `parts` that stand at a level (`Type u`, `Sort u`, `c.{u}`; not a variable of
/// that name), as far as `taken` says, macro scopes kept. A splice of a quotation names none.
fn written_levels(parts: &[Syntax], taken: Taken) -> BTreeSet<Name> {
    struct Kinds {
        sorts: [Name; 2],
        tactics: [Name; 2],
        dropped: [Name; 5],
        binders: [Name; 4],
        fun: Name,
    }
    static KINDS: OnceLock<Kinds> = OnceLock::new();
    let k = KINDS.get_or_init(|| {
        let term = |s: &str| Name::dotted(&format!("Lean.Parser.Term.{s}"));
        Kinds {
            sorts: [term("type"), term("sort")],
            tactics: [term("byTactic"), term("binderTactic")],
            dropped: [
                term("typeAscription"),
                term("show"),
                term("binderDefault"),
                Name::dotted("Lean.Parser.Termination.suffix"),
                Name::dotted("Lean.Parser.Command.declModifiers"),
            ],
            binders: [
                term("explicitBinder"),
                term("implicitBinder"),
                term("strictImplicitBinder"),
                term("instBinder"),
            ],
            fun: term("basicFun"),
        }
    });
    let mut out = BTreeSet::new();
    let mut stack: Vec<(&Syntax, bool)> = parts.iter().map(|p| (p, taken == Taken::Any)).collect();
    while let Some((stx, in_level)) = stack.pop() {
        if stx.is_ident() {
            if in_level {
                out.insert(stx.get_id().clone());
            }
            continue;
        }
        let kind = stx.get_kind();
        let left_out = k.tactics.contains(&kind) || stx.is_antiquot();
        if left_out || (taken == Taken::Kept && k.dropped.contains(&kind)) {
            continue;
        }
        let in_level = in_level || k.sorts.contains(&kind);
        // `fun (x : T) => ..`: a binder there is parsed as the term `(x : T)`.
        if taken == Taken::Kept && kind == k.fun {
            let binders = stx.get_arg(0).get_args().iter();
            stack.extend(binders.flat_map(|b| b.get_args()).map(|a| (a, in_level)));
        }
        let binder = k.binders.contains(&kind);
        // `.{` and the levels behind it: `explicitUnivSuffix` (`Lean/Parser/Term.lean`).
        let mut behind = false;
        for (i, a) in stx.get_args().iter().enumerate() {
            if !(binder && i == 1) {
                stack.push((a, in_level || behind));
            }
            behind = a.is_atom() && a.get_atom_val().trim() == ".{";
        }
    }
    out
}

/// Whether the text of `parts` shows a use of the universe name `u`. Lean collects the levels
/// of the ELABORATED type and value, so only a level counts, and only where the elaborated term
/// keeps it ([`Taken::Kept`]). WIDER than Lean where a use stands only elsewhere.
fn uses_universe(parts: &[Syntax], u: &Name) -> bool {
    written_levels(parts, Taken::Kept).contains(u)
}

/// `Scope.levelNames`, and what the `variable` commands in force add to it where a declaration
/// is elaborated.
#[derive(Clone, Debug, Default)]
pub(super) struct ScopeLevels {
    /// The names of the `universe` commands in force.
    universes: Vec<Name>,
    /// The names of one component that the binders of the `variable` commands in force write at
    /// a level: [`auto_bound`] tells which of them are declared.
    variables: BTreeSet<Name>,
    /// One of these binders sets an option for a term in it (`set_option .. in`).
    set_option: bool,
    /// Every other identifier of these binders, for a macro that puts it at a level.
    idents: BTreeSet<Name>,
    /// A macro or elaborator from outside the toolchain can have rewritten one of them.
    rewritten: bool,
    /// One stands in them: it can name its levels `u_1`, `u_2`, ..
    numbered: bool,
}

impl ScopeLevels {
    /// Why Lean takes the universe name `u` for declared where a declaration stands `at` such a
    /// place, or may.
    fn declares(&self, u: &Name, at: &Place) -> Option<String> {
        if self.universes.contains(u) {
            return Some(format!("the universe `{u}` is declared already"));
        }
        let auto = at.options.get_bool(&Name::mk_simple("autoImplicit"), true)
            && (self.set_option || auto_bound(u, at.options));
        if auto && self.variables.contains(u) {
            return Some(format!(
                "the universe `{u}` is declared already, by the binders of a `variable` command"
            ));
        }
        let given = (at.rewritten || self.rewritten) && self.idents.contains(u);
        let index = u.to_string();
        let index = index.strip_prefix("u_").unwrap_or_default();
        let made = !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit());
        (given || (self.numbered && made)).then(|| {
            format!("a macro or elaborator in a `variable` command can declare the universe `{u}`")
        })
    }
}

/// What counts of the place a declaration stands at.
struct Place<'a> {
    /// The namespace.
    curr: &'a Name,
    scope: &'a ScopeLevels,
    options: &'a Options,
    /// A rule from outside the toolchain on a toolchain kind is in force: it can rewrite the
    /// binders of a `variable` that the declaration elaborates.
    rewritten: bool,
}

/// `isValidAutoBoundLevelName` (`Lean/Elab/AutoBound.lean`) of a name of one component: with
/// `relaxedAutoImplicit` off only a letter with digits, subscripts, `_` and `'` behind it.
fn auto_bound(u: &Name, options: &Options) -> bool {
    let suffix = |c: char| c.is_ascii_digit() || is_sub_script_alnum(c) || matches!(c, '_' | '\'');
    options.get_bool(&Name::mk_simple("relaxedAutoImplicit"), true)
        || matches!(u.view(), NameView::Str(_, s) if s.chars().skip(1).all(suffix))
}

/// The names of `names` that Lean can declare by itself: those of one component.
fn atomic(names: BTreeSet<Name>) -> impl Iterator<Item = Name> {
    let one = |n: &Name| matches!(n.view(), NameView::Str(pre, _) if pre.is_anonymous());
    names.into_iter().filter(one)
}

/// A universe name that a template of `stx` writes itself and a `variable` command can come to
/// hold: at a level of a `notation`, of a mixfix command or of a quoted term, or in a quoted
/// `variable` command. The levels of another quoted command are its own.
fn level_of_a_template(stx: &Syntax) -> Option<Name> {
    let command = |s: &str| Name::dotted(&format!("Lean.Parser.Command.{s}"));
    let (quot, tactic) = (command("quot"), Name::dotted("Lean.Parser.Tactic.quot"));
    let mut parts: Vec<Syntax> = Vec::new();
    if stx.is_of_kind(&command("notation")) || stx.is_of_kind(&command("mixfix")) {
        parts.push(stx.clone());
    }
    for t in stx.top_down(false).filter(|t| t.is_toolchain_quot()) {
        if t.is_of_kind(&quot) {
            let quoted = t.top_down(false);
            parts.extend(quoted.filter(|c| declares_variables(c)).cloned());
        } else if !t.is_of_kind(&tactic) {
            parts.push(t.clone());
        }
    }
    atomic(written_levels(&parts, Taken::Elaborated)).next()
}

/// Whether `mkDeclName` refuses the `protected` declaration of the written name `name` in the
/// namespace `curr`: the name an instance gets has one component.
fn protected_at_root(curr: &Name, name: &Name) -> bool {
    let root = Name::mk_simple("_root_");
    let written = name.extract_macro_scopes().name;
    if root.is_prefix_of(&written) {
        // `currNamespace := p.replacePrefix _root_ .anonymous`, `shortName := .mkSimple s`.
        return written.get_prefix() == root;
    }
    curr.is_anonymous()
        && match name.view() {
            NameView::Anonymous => true,
            NameView::Str(pre, _) | NameView::Num(pre, _) => pre.is_anonymous(),
        }
}

/// Whether `elabInitialize` refuses the modifiers of the `initialize` command `stx`.
fn initialize_refused(stx: &Syntax) -> bool {
    let modifiers = stx.get_arg(0);
    let compute = modifiers.get_arg(4);
    let meta = Name::dotted("Lean.Parser.Command.meta");
    !modifiers.get_arg(3).is_none()
        || !(compute.is_none() || compute.get_arg(0).is_of_kind(&meta))
        || !modifiers.get_arg(6).is_none()
}

/// What Lean refuses of the declaration `elems` holds alone, or of the elements of a block, `at`
/// this place: the name of the declaration and Lean's reason.
fn refused(elems: &[Syntax], at: &Place) -> Option<(Name, String)> {
    let curr = at.curr;
    for stx in elems {
        let declared = declared_names(stx);
        let named = |d: &DeclaredName| {
            full_declared_name(curr, d).unwrap_or_else(|| Name::mk_str(curr, "inst"))
        };
        let first = |other: &str| match declared.first() {
            Some(d) => named(d),
            None => Name::mk_str(curr, other),
        };
        if stx.is_of_kind(super::decls::initialize_kind()) {
            if initialize_refused(stx) {
                let why = "`initialize` with unexpected modifiers".to_owned();
                return Some((first("initFn"), why));
            }
            continue;
        }
        if let Some(d) = declared
            .iter()
            .find(|d| d.protected && protected_at_root(curr, &d.name))
        {
            let why = "a `protected` declaration must be in a namespace".to_owned();
            return Some((named(d), why));
        }
        let Some(own) = leveled(stx) else {
            continue;
        };
        let levels = level_names(own.decl_id);
        for (i, u) in levels.iter().enumerate() {
            let why = if let Some(why) = at.scope.declares(u, at) {
                why
            } else if levels[..i].contains(u) {
                format!("the universe `{u}` is declared already")
            } else if elems
                .iter()
                .filter_map(leveled)
                .any(|e| uses_universe(e.parts, u))
            {
                continue;
            } else {
                format!("the text shows no use of the universe parameter `{u}`")
            };
            return Some((first("inst"), why));
        }
    }
    None
}

impl ContextTracker {
    /// Records the named gap of this module about `name`.
    fn note_refused(&self, name: Name, generator: String) {
        if let Some(doubt) = &self.decls.generated {
            doubt.record(DoubtHit {
                name,
                namespace: false,
                generator,
                site: AbsentSite::Declaration,
                rule: DoubtRule::RefusedHeader,
            });
        }
    }

    /// [`CommandExpander::rewrites`](super::CommandExpander::rewrites) of the command's expander.
    fn rewritten(&self, stx: &Syntax, read: TextRead) -> bool {
        let expander = self.expander.as_ref();
        expander.is_some_and(|e| e.rewrites(stx, read).is_some())
    }

    /// The question of this module for one declaration, or for the elements of a `mutual`
    /// block. Asked in mode N only.
    pub(super) fn refused_by_text(&self, elems: &[Syntax]) {
        if self.decls.generated.is_none() {
            return;
        }
        let head = self.head();
        let at = Place {
            curr: self.curr_namespace(),
            scope: &head.universes,
            options: &head.scope.options,
            // No text: only the rules in force count.
            rewritten: self.rewritten(&Syntax::Missing, TextRead::Definition),
        };
        if let Some((name, why)) = refused(elems, &at) {
            let generator = format!("Lean refuses the declaration, or may, by its text ({why})");
            self.note_refused(name, generator);
        }
    }

    /// The universe names a command declares for the scope it stands in: `addUnivLevel`
    /// (`Lean/Elab/Command.lean:1124-1130`) for a `universe` command, and the binders of a
    /// `variable` command. A template with a level that is written with `hygiene` off can declare
    /// it in a `variable` that uses it: a gap here.
    pub(super) fn read_universes(&mut self, stx: &Syntax) {
        if stx.is_of_kind(&Name::dotted("Lean.Parser.Command.universe")) {
            let names = stx.get_arg(1).get_args().iter().map(|u| u.get_id().clone());
            let scope = std::sync::Arc::make_mut(&mut self.head_mut().universes);
            scope.universes.extend(names);
        } else if declares_variables(stx) {
            let rewritten = self.rewritten(stx, TextRead::Definition);
            let numbered = self.rewritten(stx, TextRead::Levels);
            let binders = stx.get_args();
            let sets = |t: &Syntax| t.is_of_kind(&Name::dotted("Lean.Parser.Term.set_option"));
            let scope = std::sync::Arc::make_mut(&mut self.head_mut().universes);
            let levels = atomic(written_levels(binders, Taken::Elaborated));
            scope.variables.extend(levels);
            scope
                .idents
                .extend(atomic(written_levels(binders, Taken::Any)));
            scope.set_option |= binders.iter().flat_map(|b| b.top_down(false)).any(sets);
            scope.rewritten |= rewritten;
            scope.numbered |= numbered;
        }
        if !self
            .head()
            .scope
            .options
            .get_bool(&Name::mk_simple("hygiene"), true)
        {
            if let Some(u) = level_of_a_template(stx) {
                let why = format!(
                    "a template written with `hygiene` off can declare the universe `{u}` in a \
                     `variable` command, and Lean refuses a declaration that declares it again"
                );
                self.note_refused(u, why);
            }
        }
    }
}
