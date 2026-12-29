//! **Clause W6 of rule R-10: a name joined from two names that BOTH have macro scopes** (step
//! S4w, package 10; the other clauses: [`crate::env::generated`], module `scoped`).
//!
//! Lean names a constant by `++`: `currNamespace ++ shortName` (`mkDeclName`,
//! `Lean/Elab/DeclModifiers.lean:274`), `declName ++ ctorName`, `declName ++ letRecName`. Where
//! both sides have macro scopes `Name.append` panics and goes on with the ANONYMOUS name
//! (`Init/Prelude.lean:5919-5934`). The constant is then anonymous, every constant below it lands
//! at the root (`.injEq`, `.casesOn`, the inner `let rec h` as `h`), and a second one of the file
//! is refused (`checkNotAlreadyDeclared`). The port follows none of it: the command is a named
//! gap, decided by the one function that tells the two cases apart, [`Name::joined`], and never by
//! asking a result whether it is anonymous.
//!
//! The places, each with real Lean's answer (`tests/fixtures/frontend/scoped_generated/`):
//! - a declared name below a current namespace with scopes, which only `with_weak_namespace` of a
//!   template makes (`namespace` refuses such a name, `Lean/Elab/BuiltinCommand.lean`:
//!   `c10_weakns_casesOn`), the name of a `syntax` command there too (`p10_w6_syntax`);
//! - a constructor (`c10_anon_ctor`, `c10_anon_sctor`), and a computed field
//!   (`Lean/Elab/MutualInductive.lean:1642`: `p10_w6_cfield`);
//! - a `let rec` or `where` declaration below a definition (`Lean/Elab/LetRec.lean:49-50`:
//!   `c10_anon_letrec_arg`), also one inside another with scopes where the definition has none
//!   (`p10_w6_letrec2`), and one that a macro or a stored tactic puts below a name of the text
//!   with scopes, of which the port knows only that there is one: below the definition
//!   (`p10_w6_rewritten`; by reading) or a `where` or `let rec` of its text (`c2_where_hidden`);
//! - the same below an `instance` without a name: Lean gives it fresh scopes when its type names a
//!   constant with scopes or does not elaborate (`mkBaseNameWithSuffix`,
//!   `Lean/Elab/DeclNameGen.lean:219-259`: `p10_w6_inst`). The text does not show it, so such a
//!   name may always have some: wider than Lean where it has none (`p10_inst_where`). Only a
//!   `let rec` of the same text is asked (entry S4w-68);
//! - `initialize` (`Lean/Elab/Declaration.lean:360-389`). Lean defines `initFn`, with the scopes of
//!   its quotation, below the current namespace, whether a name is written or not: a join of its
//!   own where that namespace has scopes (`c2_init_weakns`). What the body declares stands below
//!   the WRITTEN name, which Lean sets by `with_decl_name%`: a `let rec` of the text
//!   (`c2_init_own`; `c2_init_own_plain` has a name without scopes and stays known) or of another
//!   one (`c2_init_hidden`, `c2_imp_init`). Without a written name it stands below `initFn` (by
//!   reading), and only a `let rec` of the same text is asked. The driver counts every
//!   `initialize` as rewritten (its elaborator may add a rule), so below a `let rec` of its text
//!   another one is asked only where a macro's own syntax stands in the text or a tactic is stored
//!   (`p10_w6_init_within`; by reading).
//!
//! Not a place: a field and the name of a parent, for Lean takes the scopes off before it joins
//! (`Lean/Elab/Structure.lean:305,385`); a `let rec` in the text of a type, for only a definition
//! lifts it to a constant (`Lean/Elab/MutualDef.lean`); a category (`declare_syntax_cat c`), for a
//! `c` that ends in a number has no quotation parser, and `Lean.Parser.Category` has no scopes.
//! Not seen (entry S4w-68): a `let rec` inside a `let rec` of ONE template that a macro puts below
//! names of another text without scopes (`c2_s68_nested`), and a `let rec` of another text below an
//! `instance` (`c2_s68_inst`) or an `initialize` without a name, or below a `let rec` of an
//! `initialize` by a rule on the toolchain's own syntax.

use super::{decls, full_declared_name, ContextTracker, DeclaredName, StructureLike};
#[cfg(feature = "instrument-faults")]
use crate::env::generated::ScopedFault;
use crate::env::generated::{AbsentSite, DoubtHit, DoubtRule, StoredTactic};
use crate::name::{add_macro_scope, Name};
use crate::syntax::Syntax;
use std::sync::OnceLock;

/// Where a name is joined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// The current namespace and the name of the declaration, the name a `with_decl_name% ?N` of
    /// its text sets, or the `initFn` of an `initialize`.
    Namespace,
    /// The current namespace and the name of a syntax-defining command.
    SyntaxName,
    /// An inductive type or a structure and its constructor.
    Constructor,
    /// An inductive type and its computed field.
    ComputedField,
    /// A declaration and a `let rec` or `where` declaration of its text.
    LetRec,
    /// A `let rec` with scopes and one inside it, below a declaration without.
    NestedLetRec,
    /// An instance or an `initialize` without a name, and a `let rec` of its text.
    Unnamed,
    /// A name of the text a `let rec` can stand below, and a `let rec` the text does not show.
    HiddenLetRec,
}

/// Two names Lean joins to the anonymous name.
struct Join {
    place: Place,
    left: Name,
    right: Name,
}

/// A name `let rec` declarations stand below.
struct Parent {
    name: Name,
    /// The place of a join below it.
    place: Place,
    /// An inductive type or a structure: it has constructors, and no `let rec` of its text is a
    /// constant, for only a definition lifts them (`Lean/Elab/MutualDef.lean`).
    structure: bool,
}

struct Kinds {
    let_rec: Name,
    with_decl_name: Name,
    ctor: Name,
    struct_ctor: Name,
    computed_field: Name,
    initialize: Name,
}

fn kinds() -> &'static Kinds {
    static KINDS: OnceLock<Kinds> = OnceLock::new();
    KINDS.get_or_init(|| Kinds {
        let_rec: Name::dotted("Lean.Parser.Term.letRecDecl"),
        with_decl_name: Name::dotted("Lean.Parser.Term.withDeclName"),
        ctor: Name::dotted("Lean.Parser.Command.ctor"),
        struct_ctor: Name::dotted("Lean.Parser.Command.structCtor"),
        computed_field: Name::dotted("Lean.Parser.Command.computedField"),
        initialize: Name::dotted("Lean.Parser.Command.initialize"),
    })
}

/// A name with scopes in the place of one the port does not know but that may have some.
fn may_have_scopes(name: &str) -> Name {
    add_macro_scope(&Name::anonymous(), &Name::mk_simple(name), 0)
}

/// What the tracker knows of the declaration besides its text.
struct Around<'a> {
    curr: &'a Name,
    declared: &'a [DeclaredName],
    /// A `let rec` of another text may stand below the declared name.
    hidden: bool,
    /// The same below a `let rec` of the text.
    hidden_within: bool,
}

/// A `let rec` of another text below `parent`, where the text gives that name scopes (entry S4w-68
/// names the rest).
fn hidden_join(parent: &Parent) -> Option<Join> {
    let right = may_have_scopes("let rec");
    let asked = parent.place != Place::Unnamed && parent.name.joined(&right).is_none();
    asked.then(|| Join {
        place: Place::HiddenLetRec,
        left: parent.name.clone(),
        right,
    })
}

/// The joins of the command `stx`, in no order.
fn joins(stx: &Syntax, around: &Around<'_>) -> Vec<Join> {
    let k = kinds();
    let root = Name::mk_simple("_root_");
    let curr = around.curr;
    let mut found = Vec::new();
    let mut below_curr = |name: &Name, place: Place| {
        if !root.is_prefix_of(name) && curr.joined(name).is_none() {
            found.push(Join {
                place,
                left: curr.clone(),
                right: name.clone(),
            });
        }
    };
    let mut parents: Vec<Parent> = Vec::new();
    for d in around.declared {
        let Some(full) = full_declared_name(curr, d) else {
            let name = may_have_scopes("inst");
            below_curr(&name, Place::Unnamed);
            parents.push(Parent {
                name,
                place: Place::Unnamed,
                structure: false,
            });
            continue;
        };
        below_curr(&d.name, Place::Namespace);
        parents.push(Parent {
            name: full,
            place: Place::LetRec,
            structure: d.structure_like != StructureLike::No,
        });
    }
    if let Some((name, _)) = decls::syntax_written_name(stx) {
        below_curr(&name, Place::SyntaxName);
    }
    if stx.is_of_kind(&k.initialize) {
        // `initFn` is defined in both forms; the body stands below it only where no name is
        // written (`with_decl_name%`).
        let init_fn = may_have_scopes("initFn");
        below_curr(&init_fn, Place::Namespace);
        if parents.is_empty() {
            parents.push(Parent {
                name: init_fn,
                place: Place::Unnamed,
                structure: false,
            });
        }
    } else if parents.is_empty() {
        // No name of the text: Lean's own (`_example`, `_eval`) or none. No scopes in any.
        parents.push(Parent {
            name: Name::anonymous(),
            place: Place::LetRec,
            structure: false,
        });
    }
    if around.hidden {
        found.extend(parents.iter().filter_map(hidden_join));
    }
    // `quoted`: the text of a quotation is syntax, nothing of it is declared below this command
    // but what stands in an antiquotation. A quotation by its KIND (entry S4w-62): the content of
    // a node that a user's `syntax (name := X.quot)` makes is elaborated.
    let mut stack: Vec<(&Syntax, usize, bool)> =
        (0..parents.len()).map(|i| (stx, i, false)).collect();
    while let Some((t, mut at, quoted)) = stack.pop() {
        let Syntax::Node(node) = t else { continue };
        let quoted = (quoted || t.is_toolchain_quot()) && !t.is_antiquot();
        let of_type = parents[at].structure;
        let joined = if quoted {
            None
        } else if !of_type && node.kind == k.let_rec {
            // letRecDecl: docComment?, attributes?, letDecl, suffix; the declaration's `letId`.
            let id = t.get_arg(2).get_arg(0).get_arg(0).get_arg(0);
            Some((id, parents[at].place))
        } else if of_type && node.kind == k.ctor {
            Some((t.get_arg(3), Place::Constructor))
        } else if of_type && node.kind == k.struct_ctor {
            Some((t.get_arg(1), Place::Constructor))
        } else if of_type && node.kind == k.computed_field {
            Some((t.get_arg(1), Place::ComputedField))
        } else {
            None
        };
        // The name the parts of the node stand below, where it is another one.
        let mut below = None;
        if let Some((id, place)) = joined.filter(|(id, _)| id.is_ident()) {
            let parent = &parents[at];
            match parent.name.joined(id.get_id()) {
                None => found.push(Join {
                    place,
                    left: parent.name.clone(),
                    right: id.get_id().clone(),
                }),
                Some(name) if node.kind == k.let_rec => {
                    let nested = place == Place::LetRec && !parent.name.has_macro_scopes();
                    let place = if nested { Place::NestedLetRec } else { place };
                    below = Some((name, place));
                }
                Some(_) => {}
            }
        } else if !quoted && node.kind == k.with_decl_name && t.get_arg(2).is_ident() {
            // `with_decl_name% N e`: what `e` declares stands below `N`, `?N` below the current
            // namespace (`Lean/Elab/BuiltinTerm.lean:269-273`).
            let written = t.get_arg(2).get_id();
            let name = if t.get_arg(1).is_none() {
                Some(written.clone())
            } else {
                curr.joined(written)
            };
            match name {
                Some(name) => below = Some((name, Place::LetRec)),
                None => found.push(Join {
                    place: Place::Namespace,
                    left: curr.clone(),
                    right: written.clone(),
                }),
            }
        }
        if let Some((name, place)) = below {
            let parent = Parent {
                name,
                place,
                structure: false,
            };
            if around.hidden_within {
                found.extend(hidden_join(&parent));
            }
            parents.push(parent);
            at = parents.len() - 1;
        }
        stack.extend(node.args.iter().map(|a| (a, at, quoted)));
    }
    found
}

impl ContextTracker {
    /// Whether `stx` holds a node of a kind that no module of the toolchain declares: syntax of the
    /// file or of an import. A kind of one component that nothing declares is Lean's own (`null`,
    /// `num`, `choice`).
    fn uses_syntax_of_a_macro(&self, stx: &Syntax) -> bool {
        stx.top_down(false).any(|t| {
            let Syntax::Node(node) = t else { return false };
            let kind = &node.kind;
            (self.decls.is_declared(kind) || !kind.is_atomic()) && !self.decls.is_certain(kind)
        })
    }

    /// Clause W6 (module documentation): records the named gap of a command in which Lean joins
    /// two names with macro scopes. `rewritten`: a macro of the file or of an import may rewrite
    /// the text of a definition.
    pub(super) fn note_joined_scoped_names(
        &self,
        stx: &Syntax,
        curr: &Name,
        declared: &[DeclaredName],
        rewritten: bool,
    ) {
        let Some(g) = self.decls.generated.as_ref() else {
            return;
        };
        let definition = declared
            .iter()
            .any(|d| d.structure_like == StructureLike::No);
        let stored = g.stored_tactic() != StoredTactic::None;
        let hidden = definition && (rewritten || stored) && g.let_rec_of_a_template();
        // Of an `initialize` `rewritten` says nothing: it always holds.
        let hidden_within = hidden
            && (stored || !stx.is_of_kind(&kinds().initialize) || self.uses_syntax_of_a_macro(stx));
        let around = Around {
            curr,
            declared,
            hidden,
            hidden_within,
        };
        let found = joins(stx, &around);
        #[cfg(feature = "instrument-faults")]
        let found = found
            .into_iter()
            .filter(|j| !join_not_asked(g.fault_scoped, j.place));
        // What the text shows comes before what is only possible.
        let Some(join) = found
            .into_iter()
            .min_by_key(|j| j.place == Place::HiddenLetRec)
        else {
            return;
        };
        let shown = |n: &Name| format!("`{}\u{271d}`", n.erase_macro_scopes());
        // What the text shows, and what is known only as possible.
        let (right, have) = match join.place {
            Place::HiddenLetRec => ("a `let rec` of another text".to_string(), "may both have"),
            Place::Unnamed => (shown(&join.right), "may both have"),
            _ => (shown(&join.right), "both have"),
        };
        g.record(DoubtHit {
            name: Name::anonymous(),
            namespace: false,
            generator: format!(
                "the command joins {} and {right}, which {have} macro scopes: Lean's `Name.append` gives the anonymous name, and what it declares below that one stands at the root",
                shown(&join.left)
            ),
            site: AbsentSite::Declaration,
            rule: DoubtRule::JoinedScopes,
        });
    }
}

/// How many joins the text of the command `stx` shows, for the unit tests of the module above.
#[cfg(test)]
pub(super) fn joined_places(stx: &Syntax, declared: &[DeclaredName]) -> usize {
    let around = Around {
        curr: &Name::anonymous(),
        declared,
        hidden: false,
        hidden_within: false,
    };
    joins(stx, &around).len()
}

/// The planted faults of clause W6: the clause as a whole, and one per place.
#[cfg(feature = "instrument-faults")]
fn join_not_asked(fault: Option<ScopedFault>, place: Place) -> bool {
    let left_out = match fault {
        Some(ScopedFault::JoinsNotAsked) => return true,
        Some(ScopedFault::JoinWithNamespaceNotAsked) => Place::Namespace,
        Some(ScopedFault::JoinWithSyntaxNameNotAsked) => Place::SyntaxName,
        Some(ScopedFault::JoinWithConstructorNotAsked) => Place::Constructor,
        Some(ScopedFault::JoinWithComputedFieldNotAsked) => Place::ComputedField,
        Some(ScopedFault::JoinWithLetRecNotAsked) => Place::LetRec,
        Some(ScopedFault::JoinBelowLetRecNotAsked) => Place::NestedLetRec,
        Some(ScopedFault::JoinBelowUnnamedNotAsked) => Place::Unnamed,
        Some(ScopedFault::JoinWithHiddenLetRecNotAsked) => Place::HiddenLetRec,
        _ => return false,
    };
    place == left_out
}
