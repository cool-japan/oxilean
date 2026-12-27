//! The lists of rule (a), per kind of constant: which lowercase component a generator of the
//! pinned source can have put right below a constant (moved out of the module's file in the
//! seventh run of step S4v by a script, no body changed).

use crate::name::Name;

/// **Rule (a)'s closed list below a structure without parents** (step S4v, entry 4): the
/// lowercase components a generator of the pinned source puts right below such a structure
/// `S` (the constructor and the fields are entered as members; `_` components are rule (c);
/// reserved names rule (e); the written `where` / `let rec` names and the conditional
/// members, `ext` / `ext_iff` under `@[ext]` and `ofNat` / `ofNat_ctorIdx` with a `deriving`
/// clause, are asked beside it):
/// - the kernel's recursor `rec` and `rec_<n>` of nested occurrences
///   (`Lean/Elab/MutualInductive.lean:1249`, `Lean/Meta/IndPredBelow.lean:226-231`);
/// - `mkAuxConstructions` (`Lean/Elab/MutualInductive.lean:1546-1561`): `casesOn`, `recOn`,
///   `brecOn`, `below` (`Lean/AuxRecursor.lean:16-24`; `below_<n>`, `brecOn_<n>` of nested
///   occurrences, `Lean/Meta/Constructions/BRecOn.lean:229`,
///   `Lean/Meta/IndPredBelow.lean:228-231`), `ctorIdx` (`Lean/Meta/Constructions/CtorIdx.lean:27`),
///   `ctorElimType`, `ctorElim` (`Lean/Meta/Constructions/CtorElim.lean:67,70`),
///   `noConfusionType`, `noConfusion` (`Lean/Meta/Constructions/NoConfusion.lean:54,211`);
/// - the default constructor `mk` (`Lean/Elab/Structure.lean:240`; entered when the text gives
///   no constructor, listed for the case it gives one: wider than Lean);
/// - the auxiliary declarations made while `S` is the declaration being elaborated
///   (`Term.withDeclName view0.declName`, `Lean/Elab/MutualInductive.lean:1567`): `match_<n>`
///   (`Lean/Meta/Match/Match.lean:1119`; real Lean: `pl_gen_structaux`) and `proof_<n>`
///   (`Lean/Meta/Tactic/AuxLemma.lean:49`);
/// - the names `isAutoDeclOrPrivate_Internal` (`Lean/AutoDecl.lean:26-45`) counts as generated
///   below an inductive type besides those above: `ndrec`, `ndrecOn`, `toCtorIdx`, `ofNat` and
///   the prefixes `unsafe_`, `grind_` (no generator of the pinned source makes the first three
///   below a structure; listed as Lean lists them: wider, never narrower).
///
/// Real Lean on a structure without parents with `@[ext]` (reviewer B's probe case G,
/// `handover/w11-s4t-check/b/probes/p2.out`): right below it `casesOn`, `ctorIdx`, `ext`,
/// `ext_iff`, the fields, `mk`, `noConfusion`, `noConfusionType`, `rec`, `recOn` and `_`
/// names; every one is on the list or a member.
pub(crate) fn parentless_component_generated(s: &str) -> bool {
    inductive_listed(s) || reserved_component(s)
}

/// The shape `<kind>_<i>(_<j>)*` of an auxiliary declaration name: `mkUniqueName`
/// (`Lean/CoreM.lean:102-124`) appends the generator's indices, the parents' first
/// (`g.idxs.foldr (fun i n => n.appendIndexAfter i) base`; `mkChild`, `:126-128`, for every
/// branch of parallel elaboration), so `match_1` and `match_1_2` are both generated names.
fn aux_indexed(s: &str, kind: &str) -> bool {
    s.strip_prefix(kind).is_some_and(|rest| {
        !rest.is_empty()
            && rest
                .split('_')
                .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// The `kind`s of the auxiliary declarations a command makes while it names no declaration
/// (rule R1; step S4w, part B): then the name generator's prefix is the private form of the
/// anonymous name (`Lean/Elab/Command.lean:161`), so the constant's user name is
/// `<kind>_<i>(_<j>)*` at the ROOT, whatever the current namespace.
///
/// Not a list of names but the `kind` arguments without a leading underscore among ALL callers
/// of `mkAuxDeclName` in the pinned source (`Lean/CoreM.lean:149`): `match`
/// (`Lean/Elab/Match.lean:1159`, `Lean/Elab/BuiltinDo/Match.lean:193`,
/// `Lean/Meta/IndPredBelow.lean:364`), `unsafe` and `unsafe_impl`
/// (`Lean/Elab/BuiltinNotation.lean:562,565`), `grind`
/// (`Lean/Meta/Tactic/Grind/Main.lean:513`). Every other caller passes a kind that begins with
/// `_` (or the default `_aux` / `_proof`, `Lean/Meta/Tactic/AuxLemma.lean:49`), which rule (c)
/// holds already.
pub(crate) const ROOT_AUX_KINDS: [&str; 4] = ["match_", "unsafe_", "unsafe_impl_", "grind_"];

/// Whether `s`, as the FIRST component of a user name, has the shape of such an auxiliary.
pub(crate) fn root_auxiliary(s: &str) -> bool {
    ROOT_AUX_KINDS.iter().any(|kind| aux_indexed(s, kind))
}

/// A component with the shape of a reserved name (rule (e) answers for the name itself; a
/// name DEEPER than a reserved one, as an auxiliary declaration made while the reserved name
/// is realized, `Lean/Meta/Basic.lean:3014-3016`, is rule (a)'s: the component right below
/// the constant is then the reserved shape).
fn reserved_component(s: &str) -> bool {
    super::decls::is_reserved_name_candidate(&Name::mk_simple(s))
}

/// **Rule (a)'s list below a definition** (third run of step S4v, item 1): the lowercase
/// components a generator of the pinned source puts right below a constant made by `def`,
/// `theorem`, `abbrev`, `opaque`, `axiom` or a named `instance` (`_` components are rule (c);
/// the written `where` / `let rec` names are asked beside it; an instance name of a
/// `deriving` clause lies in the current namespace, rule (b)):
/// - the auxiliary declarations of `mkAuxDeclName` (`Lean/CoreM.lean:149-153`,
///   `<prefix>.<kind>_<indices>` with the prefix `withDeclNameForAuxNaming declName`,
///   `Lean/Elab/Term/TermElabM.lean:710-714`, `Lean/Elab/PreDefinition/Basic.lean:125`,
///   `Lean/Meta/Basic.lean:3016`). Every caller of the pinned source and its kind: `match`
///   (`Lean/Elab/Match.lean:1159`, `Lean/Elab/BuiltinDo/Match.lean:193`,
///   `Lean/Meta/IndPredBelow.lean:364`), `unsafe` and `unsafe_impl`
///   (`Lean/Elab/BuiltinNotation.lean:562,565`), `grind` (`Lean/Meta/Tactic/Grind/Main.lean:513`);
///   all others start with `_` (`_proof` `Lean/Meta/Tactic/AuxLemma.lean:49`, `_simp`
///   `Lean/Meta/Tactic/Simp/SimpTheorems.lean:508`, `_cbv_eval`, `_aux`, `_auto`, `_private`,
///   `_impossible`, `_native.…`, `_sparseCasesOn`, `_expr_def`, `_cert_def`,
///   `_reflection_def`, `_regBuiltin.…` `Lean/Compiler/InitAttr.lean:167`). `proof_<n>` is
///   listed as Lean's own list of generated names has it (`isAutoDeclOrPrivate_Internal`,
///   `Lean/AutoDecl.lean:33-37`: the prefixes `proof_`, `match_`, `unsafe_`, `grind_`), and
///   those four are taken as prefixes as there: wider, never narrower;
/// - `mutual`, the packed function of a `partial_fixpoint` group
///   (`Lean/Elab/PreDefinition/PartialFixpoint/Main.lean:196-200`);
/// - `formatter` and `parenthesizer`, compiled below a parser definition of the current file
///   when a parser attribute names it (`Lean/ParserCompiler.lean:93`, the names
///   `Lean/PrettyPrinter/Formatter.lean:77`, `Lean/PrettyPrinter/Parenthesizer.lean:132`;
///   an imported constant is refused, `:100`);
/// - `getArgs` (`Lean/Elab/DocString.lean:682`: the argument parser of a `doc_role`,
///   `doc_code_block`, `doc_directive` or `doc_command` implementation) and `mdRenderer`
///   (`:1250`: `doc_inline_md`, `doc_block_md`);
/// - `spec`, the theorem of a declaration with `given` / `requires` / `ensures` / `throws`
///   clauses (`Lean/Elab/Tactic/Do/Contract.lean:127`);
/// - the reserved shapes ([`reserved_component`]).
///
/// Found by a search of every literal appended to a name in `Lean/` of the pinned source
/// (`++ \`x`, `Name.mkStr … "x"`, `.str "x"`, the `…Suffix` constants) and of every caller of
/// `mkAuxDeclName` / `mkAuxName` / `mkAuxLemma`; real Lean's answers on inputs of the port's
/// own are the test (`pl_gen_defkind`).
pub(crate) fn definition_component_generated(s: &str) -> bool {
    const EXACT: &[&str] = &[
        "mutual",
        "formatter",
        "parenthesizer",
        "getArgs",
        "mdRenderer",
        "spec",
    ];
    const PREFIXES: &[&str] = &["match_", "proof_", "unsafe_", "grind_", "_"];
    EXACT.contains(&s) || PREFIXES.iter().any(|p| s.starts_with(p)) || reserved_component(s)
}

/// **Rule (a)'s list below an inductive type** (`inductive`, `class inductive`; third run of
/// step S4v, item 1; a `coinductive` declaration has no kind and keeps the wide rule; a type
/// of a `mutual` block has its kind, and the names Lean makes there, `below_<n>`, `rec_<n>`,
/// `brecOn_<n>`, are on this list: real Lean, `pl_gen_mutualkind`): the closed list of entry 4
/// ([`parentless_component_generated`]: the generators of `mkAuxConstructions` and the
/// kernel's recursor do not ask whether the type is a structure), and, listed although the
/// kind excludes them (wider, never narrower), the names of a coinductive predicate:
/// `existential`, `existential_equiv`
/// (`Lean/Meta/MkIffOfInductiveProp.lean:367,374`), `functor_unfold`
/// (`Lean/Elab/Coinductive.lean:187`), `mutual` (`Lean/AutoDecl.lean:46`). The constructors
/// are entered as members; the computed fields are written auxiliary names; `ofNat` and
/// `ofNat_ctorIdx` of `deriving DecidableEq` on an enumeration
/// (`Lean/Elab/Deriving/DecEq.lean:232,259`) are listed whether or not the declaration has a
/// `deriving` clause (wider, never narrower).
pub(crate) fn inductive_component_generated(s: &str) -> bool {
    const MORE: &[&str] = &[
        "ofNat_ctorIdx",
        "existential",
        "existential_equiv",
        "functor_unfold",
        "mutual",
    ];
    parentless_component_generated(s) || MORE.contains(&s)
}

fn inductive_listed(s: &str) -> bool {
    const EXACT: &[&str] = &[
        "rec",
        "casesOn",
        "recOn",
        "brecOn",
        "below",
        "ctorIdx",
        "ctorElimType",
        "ctorElim",
        "noConfusionType",
        "noConfusion",
        "mk",
        "ndrec",
        "ndrecOn",
        "toCtorIdx",
        "ofNat",
    ];
    const INDEXED: &[&str] = &["rec_", "below_", "brecOn_"];
    const AUX: &[&str] = &["match_", "proof_"];
    const PREFIXES: &[&str] = &["unsafe_", "grind_", "_"];
    EXACT.contains(&s)
        || INDEXED.iter().any(|p| {
            s.strip_prefix(p)
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        })
        || AUX.iter().any(|p| aux_indexed(s, p))
        || PREFIXES.iter().any(|p| s.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::root_auxiliary;
    use crate::env::generated::GeneratedDoubt;

    #[test]
    fn a_root_auxiliary_has_the_shape_of_a_generated_name() {
        let doubt = GeneratedDoubt::default();
        for s in [
            "match_1",
            "match_1_2",
            "unsafe_impl_3",
            "unsafe_2",
            "grind_10",
        ] {
            assert!(root_auxiliary(s), "{s}");
            assert!(doubt.root_aux_in_doubt(s), "{s}");
        }
        // `proof_1` is rule (a)'s, `_aux_1` rule (c)'s.
        for s in [
            "match_",
            "match_x",
            "match_1x",
            "match_1_",
            "matcher_1",
            "proof_1",
            "_aux_1",
        ] {
            assert!(!root_auxiliary(s), "{s}");
        }
    }

    #[cfg(feature = "instrument-faults")]
    #[test]
    fn the_root_auxiliary_faults_narrow_the_shape() {
        let one_index = GeneratedDoubt {
            fault_root_aux_one_index: true,
            ..GeneratedDoubt::default()
        };
        assert!(!one_index.root_aux_in_doubt("match_1_2"));
        assert!(one_index.root_aux_in_doubt("unsafe_impl_3"));
        let only_match = GeneratedDoubt {
            fault_root_aux_only_match: true,
            ..GeneratedDoubt::default()
        };
        assert!(!only_match.root_aux_in_doubt("grind_1"));
        assert!(only_match.root_aux_in_doubt("match_1"));
        let off = GeneratedDoubt {
            fault_root_aux_off: true,
            ..GeneratedDoubt::default()
        };
        assert!(!off.root_aux_in_doubt("match_1"));
    }
}
