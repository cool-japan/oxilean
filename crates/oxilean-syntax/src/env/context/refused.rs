//! **What the text of a declaration says about Lean refusing it** (step S4w, part B, entries
//! S4w-104 to S4w-106, and S4w-51 in part): the port enters every declaration it reads, Lean only
//! the ones it accepts. Three of Lean's refusals can be read from the text:
//!
//! | Lean | read here |
//! |---|---|
//! | `mkDeclName` (`Lean/Elab/DeclModifiers.lean:266-289`): "protected declarations must be in a namespace" | `protected` with a name of one component where no namespace is open, or below `_root_` alone. A name with macro scopes has more components: accepted. |
//! | `expandDeclId` (`:317-345`): the universe name is declared | a name of `.{u, ..}` written twice, or one of a `universe` command in force (S4w-106) |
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
//! refusals no text shows. Planted fault: `FrontendFault::RefusedHeaderUnchecked`.

use super::decls::{declared_names, full_declared_name, level_names, leveled, DeclaredName};
use super::ContextTracker;
use crate::env::generated::{AbsentSite, DoubtHit, DoubtRule};
use crate::name::{Name, NameView};
use crate::syntax::Syntax;
use std::sync::OnceLock;

/// Whether the text of `parts` shows a use of the universe name `u`. Lean collects the levels
/// of the ELABORATED type and value, so only a level counts (`Type u`, `Sort u`, `c.{u}`; not a
/// variable of that name), and only where the elaborated term keeps it: not the type of
/// `(e : T)` and of `show T`, a proof, a default value or a termination hint. WIDER than Lean
/// where a use stands only there.
fn uses_universe(parts: &[Syntax], u: &Name) -> bool {
    static KINDS: OnceLock<([Name; 2], [Name; 7], Name)> = OnceLock::new();
    let (sorts, dropped, fun) = KINDS.get_or_init(|| {
        let term = |s: &str| Name::dotted(&format!("Lean.Parser.Term.{s}"));
        (
            [term("type"), term("sort")],
            [
                term("typeAscription"),
                term("show"),
                term("byTactic"),
                term("binderDefault"),
                term("binderTactic"),
                Name::dotted("Lean.Parser.Termination.suffix"),
                Name::dotted("Lean.Parser.Command.declModifiers"),
            ],
            term("basicFun"),
        )
    });
    let mut stack: Vec<(&Syntax, bool)> = parts.iter().map(|p| (p, false)).collect();
    while let Some((stx, in_level)) = stack.pop() {
        if stx.is_ident() {
            if in_level && stx.get_id() == u {
                return true;
            }
            continue;
        }
        let kind = stx.get_kind();
        if dropped.contains(&kind) {
            continue;
        }
        let in_level = in_level || sorts.contains(&kind);
        // `fun (x : T) => ..`: a binder there is parsed as the term `(x : T)`.
        if kind == *fun {
            let binders = stx.get_arg(0).get_args().iter();
            stack.extend(binders.flat_map(|b| b.get_args()).map(|a| (a, in_level)));
        }
        // `.{` and the levels behind it: `explicitUnivSuffix` (`Lean/Parser/Term.lean`).
        let mut behind = false;
        for a in stx.get_args() {
            stack.push((a, in_level || behind));
            behind = a.is_atom() && a.get_atom_val().trim() == ".{";
        }
    }
    false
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

/// What Lean refuses of the declaration `elems` holds alone, or of the elements of a block, in
/// the namespace `curr` with the levels `scope` of the `universe` commands in force: the name of
/// the declaration and Lean's reason.
fn refused(elems: &[Syntax], curr: &Name, scope: &[Name]) -> Option<(Name, String)> {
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
            let why = if scope.contains(u) || levels[..i].contains(u) {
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
    /// The question of this module for one declaration, or for the elements of a `mutual`
    /// block, recorded as the named gap. Asked in mode N only.
    pub(super) fn refused_by_text(&self, elems: &[Syntax]) {
        let Some(doubt) = &self.decls.generated else {
            return;
        };
        let scope = &self.head().universes;
        let Some((name, why)) = refused(elems, self.curr_namespace(), scope) else {
            return;
        };
        doubt.record(DoubtHit {
            name,
            namespace: false,
            generator: format!("Lean refuses the declaration, or may, by its text ({why})"),
            site: AbsentSite::Declaration,
            rule: DoubtRule::RefusedHeader,
        });
    }

    /// `addUnivLevel` (`Lean/Elab/Command.lean:1124-1130`) for a `universe` command.
    pub(super) fn read_universes(&mut self, stx: &Syntax) {
        if stx.is_of_kind(&Name::dotted("Lean.Parser.Command.universe")) {
            let names = stx.get_arg(1).get_args().iter().map(|u| u.get_id().clone());
            std::sync::Arc::make_mut(&mut self.head_mut().universes).extend(names);
        }
    }
}
