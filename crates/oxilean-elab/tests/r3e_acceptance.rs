//! The acceptance rows of round 3, elaborator side (R3-E0, S1-01, R3-E4, R3-E8, S1-03, S1-04,
//! S1-05, S1-08): per declaration of the `r3e_*` fixtures (recorded with real Lean 4.37) and of
//! the class minima of the first sweep, the outcome OxiLean must show.
//!
//! - `NoUser`: no diagnostic of the declaration is charged to the user (Lean accepts it, or
//!   OxiLean names its own limit).
//! - `Checked`: the declaration is checked (no diagnostic at all).
//! - `Named`: Lean reports an error; OxiLean names its own limit there (no user charge).
//! - `User`: a diagnostic of the declaration is charged to the user, and its first line has the
//!   class of Lean's message there (the words before the first quoted term: "Unknown
//!   identifier", "Type mismatch", "unsolved goals", …).
//!
//! - `Says(words)`: Lean accepts; OxiLean shows the declaration `unsupported` with a named
//!   outcome containing `words`.
//! - `Admitted`: Lean accepts; every step of OxiLean's tactic proof ran (no error at all), and
//!   the declaration is admitted only because OxiLean's tactics build no proof term yet.
//!
//! The `step` column says which step of the design closes the row (1: the verdict; 2: the
//! prelude's `congrArg`; 3: certain distinctness of types; 4: structures and the declarations
//! like them, D3; 5: the numeral `0` against `Nat.zero`, D2; 6: `Not` / `Ne` unfolding,
//! universe parameters, and the other entries of the second fixer: S1-07, R3-m3, R3-m6; 7:
//! `specialize` and `apply` as Lean, S1-06 and S1-14; 8: the status vocabulary, the headers and
//! the `#`-commands, D5: R3-E6, S1-15, R3-m1). The comparisons of steps 7 and 8 with Lean's
//! records are in `r3e_acceptance/step7_8.rs`.

#[path = "step_oracle/records.rs"]
#[allow(dead_code)]
mod records;

use oxilean_elab::frontend::{
    elaborate_source, environment, DeclStatus, EnvSetup, FileElab, FrontendOptions, Severity,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Want {
    NoUser,
    Checked,
    User,
    /// Lean reports an error, and OxiLean names its own limit (a true error turned into a
    /// named outcome: allowed by the design, counted by `no_false_accusation.rs`).
    Named,
    /// Lean accepts the declaration; OxiLean shows it `unsupported` with a named outcome whose
    /// text contains the given words (its own construct, or the declaration it uses with that
    /// declaration's own line), and charges nothing to the user.
    Says(&'static str),
    /// Lean accepts; the tactic proof ran without an error and is admitted without a proof term.
    Admitted,
}

use Want::{Admitted, Checked, Named, NoUser, Says, User};

/// (fixture, declaration, outcome, step of the design).
const ROWS: &[(&str, &str, Want, u8)] = &[
    // d1a: valid Lean (names verdict, generated suffixes, `open … in`, recursion).
    ("r3e_d1a_blame_valid", "g1", NoUser, 1),
    ("r3e_d1a_blame_valid", "g2", NoUser, 1),
    ("r3e_d1a_blame_valid", "g3", NoUser, 1),
    ("r3e_d1a_blame_valid", "g4", NoUser, 1),
    ("r3e_d1a_blame_valid", "o1", NoUser, 1),
    ("r3e_d1a_blame_valid", "o2", NoUser, 1),
    ("r3e_d1a_blame_valid", "o3", NoUser, 1),
    ("r3e_d1a_blame_valid", "o4", NoUser, 1),
    ("r3e_d1a_blame_valid", "spinUnsafe", NoUser, 1),
    ("r3e_d1a_blame_valid", "climb", NoUser, 1),
    ("r3e_d1a_blame_valid", "k6", Checked, 2),
    // d1b: true errors whose certificate step 1 gives.
    ("r3e_d1b_blame_wrong", "w4", User, 1),
    ("r3e_d1b_blame_wrong", "w5", User, 1),
    ("r3e_d1b_blame_wrong", "w6", User, 1),
    ("r3e_d1b_blame_wrong", "w7", User, 1),
    ("r3e_d1b_blame_wrong", "w8", User, 1),
    ("r3e_d1b_blame_wrong", "w10", User, 1),
    ("r3e_d1b_blame_wrong", "w13", User, 1),
    ("r3e_d1b_blame_wrong", "w16", User, 1),
    ("r3e_d1b_blame_wrong", "w17", User, 1),
    // d1b: true errors that need certain distinctness (step 3).
    ("r3e_d1b_blame_wrong", "w1", User, 3),
    ("r3e_d1b_blame_wrong", "w2", User, 3),
    ("r3e_d1b_blame_wrong", "w3", User, 3),
    ("r3e_d1b_blame_wrong", "w9", User, 3),
    ("r3e_d1b_blame_wrong", "w11", User, 3),
    ("r3e_d1b_blame_wrong", "w12", User, 3),
    ("r3e_d1b_blame_wrong", "w14", User, 3),
    // d4: the kernel boundary (step 3: Lean's message where certain, never the kernel's).
    ("r3e_d4_kernel", "t1", User, 3),
    ("r3e_d4_kernel", "t2", User, 3),
    ("r3e_d4_kernel", "t3", User, 3),
    ("r3e_d4_kernel", "t4", User, 3),
    ("r3e_d4_kernel", "t5", User, 3),
    ("r3e_d4_kernel", "t6", User, 3),
    ("r3e_d4_kernel", "t7", User, 3),
    ("r3e_d4_kernel", "t8", User, 3),
    ("r3e_d4_kernel", "t9", User, 3),
    ("r3e_d4_kernel", "t10", User, 3),
    ("r3e_d4_kernel", "good1", Checked, 3),
    ("r3e_d4_kernel", "good2", Checked, 3),
    // `d1`, `d2` compare types that are not propositions: no certificate (2.7 of the design).
    ("r3e_d4_kernel", "d1", Named, 3),
    ("r3e_d4_kernel", "d2", Named, 3),
    // The traced tactics' mismatches (step 3): `apply`, `rfl`, `assumption`, `exact`.
    ("r3e_distinct_tactics", "a1", User, 3),
    ("r3e_distinct_tactics", "a2", NoUser, 3),
    ("r3e_distinct_tactics", "r1", User, 3),
    ("r3e_distinct_tactics", "r2", User, 3),
    ("r3e_distinct_tactics", "r3", NoUser, 3),
    ("r3e_distinct_tactics", "s1", User, 3),
    ("r3e_distinct_tactics", "s2", NoUser, 3),
    ("r3e_distinct_tactics", "e1", User, 3),
    ("r3e_distinct_tactics", "e2", NoUser, 3),
    ("r3e_distinct_tactics", "e3", User, 3),
    // `rfl` on goals that are no binary relation, between the sides of `p ∧ q`, caught by
    // `first` / `any_goals`; no `[refl]` lemma stays a named outcome; `contradiction` on a goal
    // none of whose hypotheses Lean's `contradictionCore` can use is the user's error.
    ("r3e_rfl_shapes", "rn1", User, 3),
    ("r3e_rfl_shapes", "rn2", User, 3),
    ("r3e_rfl_shapes", "rn3", User, 3),
    ("r3e_rfl_shapes", "rn4", User, 3),
    ("r3e_rfl_shapes", "rn5", User, 3),
    ("r3e_rfl_shapes", "rn6", NoUser, 3),
    ("r3e_rfl_shapes", "rn7", NoUser, 3),
    ("r3e_rfl_shapes", "rn8", Named, 3),
    ("r3e_rfl_shapes", "tc1", User, 3),
    // Term-mode mismatches at each place of D4 (a `def` body, a `fun` applied, a `fun` body,
    // an anonymous constructor), and a correct application.
    ("r3e_distinct_terms", "dp", User, 3),
    ("r3e_distinct_terms", "ea", User, 3),
    ("r3e_distinct_terms", "eb", User, 3),
    ("r3e_distinct_terms", "ec", Checked, 3),
    ("r3e_distinct_terms", "ed", User, 3),
    // Step 4 (decision D3, S1-11): `structure`, `class`, `inductive`, `instance` are named
    // outcomes at their own lines; every user says which declaration it uses, with that
    // declaration's own line (or the nearest declaration it uses that OxiLean did not elaborate,
    // with its own line).
    (
        "r3e_d1a_blame_valid",
        "Light",
        Says("`inductive` declarations"),
        4,
    ),
    (
        "r3e_d1a_blame_valid",
        "light_on",
        Says("uses `Light` (line 31)"),
        4,
    ),
    (
        "r3e_d1a_blame_valid",
        "Light.same",
        Says("uses `Light` (line 31)"),
        4,
    ),
    (
        "r3e_d1a_blame_valid",
        "light_same",
        Says("uses `Light` (line 31)"),
        4,
    ),
    (
        "r3e_d1a_blame_valid",
        "Pair2",
        Says("`structure` declarations"),
        4,
    ),
    (
        "r3e_d1a_blame_valid",
        "p0",
        Says("uses `Pair2` (line 41)"),
        4,
    ),
    (
        "r3e_d1a_blame_valid",
        "p0_a",
        Says("uses `p0` (line 45)"),
        4,
    ),
    (
        "r3e_d1a_blame_valid",
        "p0_1",
        Says("uses `p0` (line 45)"),
        4,
    ),
    (
        "r3e_d1a_blame_valid",
        "p0_fn",
        Says("uses `Pair2` (line 41)"),
        4,
    ),
    (
        "r3e_d1a_blame_valid",
        "Marked",
        Says("`class` declarations"),
        4,
    ),
    (
        "r3e_d1a_blame_valid",
        "natMarked",
        Says("uses `Marked` (line 53)"),
        4,
    ),
    (
        "r3e_d3_structure",
        "Span",
        Says("`structure` declarations"),
        4,
    ),
    (
        "r3e_d3_structure",
        "Span.width",
        Says("uses `Span` (line 1)"),
        4,
    ),
    (
        "r3e_d3_structure",
        "Span.flip",
        Says("uses `Span` (line 1)"),
        4,
    ),
    (
        "r3e_d3_structure",
        "unitSpan",
        Says("uses `Span` (line 1)"),
        4,
    ),
    (
        "r3e_d3_structure",
        "flip_lo",
        Says("uses `Span` (line 1)"),
        4,
    ),
    ("r3e_d3_structure", "mk_lo", Says("uses `Span` (line 1)"), 4),
    (
        "r3e_d3_structure",
        "span_eta",
        Says("uses `Span` (line 1)"),
        4,
    ),
    ("r3e_d3_structure", "between_structs", Checked, 4),
    (
        "r3e_d3_structure",
        "Tagged",
        Says("`structure` declarations"),
        4,
    ),
    (
        "r3e_d3_structure",
        "Tagged.retag",
        Says("uses `Tagged` (line 19)"),
        4,
    ),
    (
        "r3e_d3_structure",
        "retag_val",
        Says("uses `Tagged` (line 19)"),
        4,
    ),
    (
        "r3e_d3_structure",
        "Witness",
        Says("`structure` declarations"),
        4,
    ),
    (
        "r3e_d3_structure",
        "w0",
        Says("uses `Witness` (line 27)"),
        4,
    ),
    (
        "r3e_d3_structure",
        "Wide",
        Says("`structure` declarations"),
        4,
    ),
    (
        "r3e_d3_structure",
        "wideLo",
        Says("uses `Wide` (line 33)"),
        4,
    ),
    (
        "r3e_d3_structure",
        "Opts",
        Says("`structure` declarations"),
        4,
    ),
    (
        "r3e_d3_structure",
        "defaultOpts",
        Says("uses `Opts` (line 38)"),
        4,
    ),
    ("r3e_d3_structure", "Sized", Says("`class` declarations"), 4),
    (
        "r3e_d3_structure",
        "sizeOf2",
        Says("uses `Sized` (line 44)"),
        4,
    ),
    ("r3e_d3_structure", "Dot", Says("and derive Repr"), 4),
    ("r3e_d3_structure", "after_structs", Checked, 4),
    ("r3e_d3_structure", "nest_field", Checked, 4),
    (
        "r3e_d6_classes",
        "Tone",
        Says("`inductive` declarations"),
        4,
    ),
    (
        "r3e_d6_classes",
        "tone_refl",
        Says("uses `Tone` (line 28)"),
        4,
    ),
    ("r3e_d6_classes", "toneId", Says("uses `Tone` (line 28)"), 4),
    (
        "r3e_d6_classes",
        "swap_hi",
        Says("uses `Tone` (line 28)"),
        4,
    ),
    // Step 5 (decision D2): the literal `0` is `Nat.zero` for the unifier, the zero case of
    // `cases` / `induction` on `Nat` holds `0`, `rw` closes `Nat.zero = 0`; a term-mode `rfl`
    // whose sides certainly differ is Lean's "Type mismatch" at `rfl`.
    ("r3e_d2_numerals", "z1", Checked, 5),
    ("r3e_d2_numerals", "z2", Checked, 5),
    ("r3e_d2_numerals", "z3", Checked, 5),
    ("r3e_d2_numerals", "z4", Checked, 5),
    // `z5`'s successor case uses `Nat.succ_ne_zero`, a constant of Lean's library (named).
    ("r3e_d2_numerals", "z5", NoUser, 5),
    ("r3e_d2_numerals", "z6", Admitted, 5),
    ("r3e_d2_numerals", "z7", Admitted, 5),
    ("r3e_d2_numerals", "z8", Admitted, 5),
    ("r3e_d2_numerals", "z9", Checked, 5),
    ("r3e_d2_numerals", "z10", Checked, 5),
    ("r3e_d2_numerals", "z11", Admitted, 5),
    ("r3e_d2_numerals", "z12", Checked, 5),
    ("r3e_d2_numerals", "z13", Admitted, 5),
    ("r3e_d2_numerals", "zw1", User, 5),
    ("r3e_d2_numerals", "zw2", User, 5),
    ("r3e_d2_numerals", "zw3", User, 5),
    ("r3e_d1b_blame_wrong", "w15", User, 5),
    // Step 6 (S1-10, S1-02): `Not` / `Ne` are unfolded where a `fun` meets them and where two
    // types are unified; a universe parameter is a named outcome before the kernel is asked.
    ("r3e_d1a_blame_valid", "n1", Checked, 6),
    ("r3e_d1a_blame_valid", "n2", Checked, 6),
    ("r3e_d1a_blame_valid", "n3", Checked, 6),
    ("r3e_d1a_blame_valid", "n4", Checked, 6),
    ("r3e_d1a_blame_valid", "n5", Checked, 6),
    ("r3e_d1a_blame_valid", "n6", Checked, 6),
    ("r3e_d1a_blame_valid", "k7", Checked, 6),
    (
        "r3e_d1a_blame_valid",
        "constV",
        Says("universe parameters yet (`v`)"),
        6,
    ),
    (
        "r3e_d1a_blame_valid",
        "idW",
        Says("universe parameters yet (`w`)"),
        6,
    ),
    (
        "r3e_d1a_blame_valid",
        "constV_eq",
        Says("universe parameters yet (`v`)"),
        6,
    ), // The class fixtures of `tui-r3-fix2` (`r3f_*`, recorded with real Lean before the fixes).
    // D3: structures, inductives, classes, instances, `mutual`, `deriving instance`, behind
    // modifiers and in namespaces; every use names the declaration and its own line (S1-11).
    (
        "r3f_struct_namespace",
        "Vec2",
        Says("`structure` declarations yet"),
        4,
    ),
    (
        "r3f_struct_namespace",
        "Vec2.swap",
        Says("uses `Geo.Vec2` (line 3)"),
        4,
    ),
    (
        "r3f_struct_namespace",
        "swap_x",
        Says("uses `Geo.Vec2` (line 3)"),
        4,
    ),
    (
        "r3f_struct_namespace",
        "outside",
        Says("uses `Geo.Vec2` (line 3)"),
        4,
    ),
    ("r3f_struct_namespace", "still_fine", Checked, 4),
    (
        "r3f_struct_namespace",
        "useX",
        Says("uses `Geo.Vec2` (line 3)"),
        4,
    ),
    (
        "r3f_inductive_plain",
        "Color",
        Says("`inductive` declarations yet"),
        4,
    ),
    (
        "r3f_inductive_plain",
        "next_red",
        Says("uses `Color` (line 1)"),
        4,
    ),
    (
        "r3f_inductive_plain",
        "favourite",
        Says("uses `Color` (line 1)"),
        4,
    ),
    (
        "r3f_inductive_plain",
        "fav_eq",
        Says("uses `Color` (line 1)"),
        4,
    ),
    ("r3f_inductive_plain", "unrelated", Checked, 4),
    (
        "r3f_class_instances",
        "Shape",
        Says("`class` declarations yet"),
        4,
    ),
    (
        "r3f_class_instances",
        "shapeBool",
        Says("uses `Shape` (line 1)"),
        4,
    ),
    (
        "r3f_class_instances",
        "shapeUnit",
        Says("uses `Shape` (line 1)"),
        4,
    ),
    (
        "r3f_class_instances",
        "areaOf",
        Says("uses `Shape` (line 1)"),
        4,
    ),
    (
        "r3f_class_instances",
        "area_nat",
        Says("uses `Shape` (line 1)"),
        4,
    ),
    ("r3f_class_instances", "myNat", Named, 4),
    (
        "r3f_class_instances",
        "my_nat_eq",
        Says("uses `myNat` (line 14)"),
        4,
    ),
    (
        "r3f_wrapped_decls",
        "Doc",
        Says("`structure` declarations yet"),
        4,
    ),
    (
        "r3f_wrapped_decls",
        "Hidden",
        Says("`inductive` declarations yet"),
        4,
    ),
    ("r3f_wrapped_decls", "Alias", Says("uses `Doc` (line 2)"), 4),
    (
        "r3f_wrapped_decls",
        "Decidable2",
        Says("`class inductive` declarations yet"),
        4,
    ),
    (
        "r3f_wrapped_decls",
        "uses_hidden",
        Says("uses `Hidden` (line 6)"),
        4,
    ),
    (
        "r3f_wrapped_decls",
        "uses_doc",
        Says("uses `Doc` (line 2)"),
        4,
    ),
    ("r3f_wrapped_decls", "plain", Checked, 4),
    (
        "r3f_indexed_self",
        "Vec",
        Says("`inductive` declarations yet"),
        4,
    ),
    (
        "r3f_indexed_self",
        "vec_nil_eq",
        Says("uses `Vec` (line 1)"),
        4,
    ),
    (
        "r3f_indexed_self",
        "Wrapper",
        Says("`structure` declarations yet"),
        4,
    ),
    (
        "r3f_indexed_self",
        "Wrapper.get",
        Says("uses `Wrapper` (line 10)"),
        4,
    ),
    (
        "r3f_indexed_self",
        "get_mk",
        Says("uses `Wrapper` (line 10)"),
        4,
    ),
    (
        "r3f_mutual_deriving",
        "even_zero",
        Says("uses `Even` (line 2)"),
        4,
    ),
    (
        "r3f_mutual_deriving",
        "Pt",
        Says("`structure` declarations yet"),
        4,
    ),
    (
        "r3f_mutual_deriving",
        "pt_eq",
        Says("uses `Pt` (line 11)"),
        4,
    ),
    ("r3f_mutual_deriving", "after", Checked, 4),
    ("r3f_namespace_gap", "ok", Checked, 4),
    (
        "r3f_namespace_gap",
        "use_bad",
        Says("uses `N.bad` (line 3)"),
        4,
    ),
    (
        "r3f_namespace_gap",
        "use_bad2",
        Says("uses `N.bad` (line 3)"),
        4,
    ),
    ("r3f_namespace_gap", "use_ok", Checked, 4),
    // D2: the literal `0` against `Nat.zero` / `Nat.succ` in terms, in `cases` / `induction`
    // / `rcases` / `obtain`, `rw` closing with `rfl`; two theorems Lean rejects.
    ("r3f_cases_literal", "c1", Admitted, 5),
    ("r3f_cases_literal", "c2", Checked, 5),
    ("r3f_cases_literal", "c3", Checked, 5),
    ("r3f_cases_literal", "c4", Checked, 5),
    ("r3f_cases_literal", "c5", Checked, 5),
    ("r3f_cases_literal", "c6", Admitted, 5),
    ("r3f_cases_literal", "c7", Admitted, 5),
    ("r3f_cases_literal", "c8", NoUser, 5),
    ("r3f_cases_literal", "c9", NoUser, 5),
    ("r3f_cases_literal", "cw1", User, 5),
    ("r3f_cases_literal", "cw2", User, 5),
    ("r3f_other_eliminators", "r1", Admitted, 5),
    ("r3f_other_eliminators", "r2", Admitted, 5),
    ("r3f_other_eliminators", "r3", NoUser, 5),
    ("r3f_other_eliminators", "r4", Admitted, 5),
    ("r3f_other_eliminators", "r5", Admitted, 5),
    // S1-10 / S1-02: `¬` / `≠` as functions, universe parameters (`sortTwo` is `Prop` against
    // `Sort 2`: the kernel's rejection, a named limit).
    ("r3f_not_ne", "u1", Checked, 6),
    ("r3f_not_ne", "u2", Checked, 6),
    ("r3f_not_ne", "u3", Checked, 6),
    ("r3f_not_ne", "u4", Checked, 6),
    ("r3f_not_ne", "NotP", Checked, 6),
    ("r3f_not_ne", "u5", Checked, 6),
    ("r3f_not_ne", "u6", Checked, 6),
    ("r3f_not_ne", "u7", Checked, 6),
    ("r3f_not_ne", "u8", Checked, 6),
    ("r3f_not_ne", "u9", Checked, 6),
    ("r3f_not_ne", "u10", Checked, 6),
    (
        "r3f_universes",
        "pairFst",
        Says("universe parameters yet (`u`)"),
        6,
    ),
    (
        "r3f_universes",
        "tyId",
        Says("universe parameters yet (`w`)"),
        6,
    ),
    (
        "r3f_universes",
        "refl_u",
        Says("universe parameters yet (`u`)"),
        6,
    ),
    (
        "r3f_universes",
        "uses_pair",
        Says("uses `pairFst` (line 3)"),
        6,
    ),
    ("r3f_universes", "no_universe", Checked, 6),
    ("r3f_universes", "sec_refl", Says("uses `γ` (line 16)"), 6),
    ("r3f_universes", "sortTwo", Named, 6),
    // S1-07: declarations after a definition the parser does not read keep their full names;
    // a term `match` OxiLean does not compile is a named outcome, not an "implicit argument"
    // (S1-10). R3-m3: section variables (contexts compared by the term oracle). R3-m6: a
    // `repeat` that ends.
    ("r3f_scopes_parse_error", "s_a", Checked, 6),
    ("r3f_scopes_parse_error", "s_b", Checked, 6),
    ("r3f_scopes_parse_error", "i1", Checked, 6),
    (
        "r3f_scopes_parse_error",
        "oops",
        Says("this `match` yet"),
        6,
    ),
    ("r3f_scopes_parse_error", "i2", Checked, 6),
    ("r3f_scopes_parse_error", "o1", NoUser, 6),
    ("r3f_scopes_parse_error", "top", Checked, 6),
    ("r3f_scopes_nested", "a1", Checked, 6),
    ("r3f_scopes_nested", "a2", Admitted, 6),
    ("r3f_scopes_nested", "g", Says("this `match` yet"), 6),
    ("r3f_scopes_nested", "a3", Checked, 6),
    ("r3f_scopes_nested", "a4", Checked, 6),
    ("r3f_scopes_nested", "a5", Checked, 6),
    ("r3f_scopes_nested", "a6", NoUser, 6),
    ("r3f_section_vars", "t1", Admitted, 6),
    ("r3f_section_vars", "d1", Admitted, 6),
    ("r3f_section_vars", "t2", Admitted, 6),
    ("r3f_repeat_ok", "rp2", User, 6),
    // Step 7 (S1-06, S1-14): `specialize` keeps Lean's hypothesis order (the orders themselves:
    // `step_7_specialize_keeps_leans_order`); `apply` fails with Lean's message
    // (`step_7_apply_fails_with_leans_message`).
    ("r3e_d6_classes", "s1", Admitted, 7),
    ("r3e_d6_classes", "s2", Admitted, 7),
    ("r3e_d6_classes", "s3", Admitted, 7),
    ("r3e_d6_classes", "s4", Admitted, 7),
    ("r3e_d6_classes", "a1", User, 7),
    ("r3e_d6_classes", "a2", User, 7),
    ("r3e_d6_classes", "a3", User, 7),
    ("r3e_d6_classes", "c1", Checked, 8),
    // Step 8 (R3-E6, S1-15, R3-m1): every declaration of `r3e_d5_status` behind its attributes,
    // modifiers and doc comment (the headers: `step_8_headers_name_the_inner_declaration`; the
    // `#`-commands: `step_8_hash_commands_answer_as_lean`).
    ("r3e_d5_status", "h1", Checked, 8),
    ("r3e_d5_status", "h2", Checked, 8),
    ("r3e_d5_status", "h3", Checked, 8),
    ("r3e_d5_status", "h4", Checked, 8),
    ("r3e_d5_status", "h5", Checked, 8),
    ("r3e_d5_status", "Nat.h6", Checked, 8),
    ("r3e_d5_status", "h7", Checked, 8),
    ("r3e_d5_status", "h8", Checked, 8),
    ("r3e_d5_status", "h9", Checked, 8),
    ("r3e_d5_status", "h10", Checked, 8),
    ("r3e_d5_status", "h11", Admitted, 8),
    // Lean: "`simp` made no progress"; OxiLean does not run `simp` (named, the block stops).
    ("r3e_d5_status", "h12", Named, 8),
    ("r3e_d5_status", "h13", User, 8),
    ("r3e_d5_status", "h14", NoUser, 8),
    ("r3e_d5_status", "h15", NoUser, 8),
    ("r3e_d5_status", "h16", Checked, 8),
    ("r3e_d5_status", "h17", Checked, 8),
    ("r3e_d5_status", "h18", Says("`instance` declarations"), 8),
];

/// The class minima of the first sweep (inline sources, Lean's verdict in the comments).
const MINIMA: &[(&str, &str, &str, Want, u8)] = &[
    // S1-01: Lean accepts both. The term proof `t1` is checked by the kernel; the tactic proof
    // `t2` runs to the end without an error, but OxiLean's tactics build no proof term yet, so it
    // is admitted (its named warning "unverified proof"), never charged to the user.
    (
        "S1-01",
        "theorem t1 (f : Nat → Nat) (a b : Nat) (h : a = b) : f a = f b := congrArg f h\n",
        "t1",
        Checked,
        2,
    ),
    (
        "S1-01",
        "theorem t2 (f : Nat → Nat) (a b : Nat) (h : a = b) : f a = f b := by\n  exact congrArg f h\n",
        "t2",
        NoUser,
        2,
    ),
    // S1-11: Lean accepts; `T` is named at its own line 1, never at the line of the unread
    // `def T.toNat` (line 5).
    (
        "S1-11",
        "inductive T where\n  | a\n  | b\n\ndef T.toNat : T → Nat\n  | .a => 0\n  | .b => 1\n\n\
         theorem t (x : T) : x = x := rfl\n",
        "t",
        Says("uses `T` (line 1)"),
        4,
    ),
    (
        "S1-11",
        "inductive T where\n  | a\n  | b\n\ndef T.toNat : T → Nat\n  | .a => 0\n  | .b => 1\n\n\
         theorem t (x : T) : x = x := rfl\n",
        "T",
        Says("`inductive` declarations"),
        4,
    ),
    // S1-10: Lean accepts both (`¬¬p` and `b ≠ a` are unfolded to a `Π`).
    (
        "S1-10",
        "theorem t1 (p : Prop) (hp : p) : ¬¬p := fun hnp => hnp hp\n\n\
         theorem t2 (a b : Nat) (h : a ≠ b) : b ≠ a := Ne.symm h\n",
        "t1 t2",
        Checked,
        6,
    ),
    // S1-02: Lean accepts both; OxiLean names its limit, never the kernel's rejection.
    (
        "S1-02",
        "universe u\n\ndef myId {α : Sort u} (a : α) : α := a\n\n\
         def myId2.{v} {α : Sort v} (a : α) : α := a\n",
        "myId",
        Says("OxiLean does not elaborate universe parameters yet (`u`)"),
        6,
    ),
    (
        "S1-02",
        "universe u\n\ndef myId {α : Sort u} (a : α) : α := a\n\n\
         def myId2.{v} {α : Sort v} (a : α) : α := a\n",
        "myId2",
        Says("OxiLean does not elaborate universe parameters yet (`v`)"),
        6,
    ),
    // S1-03 after step 4: the structure is named, and its users say so.
    (
        "S1-03",
        "structure P where\n  x : Nat\n  y : Nat\n\ndef o : P := ⟨Nat.zero, Nat.zero⟩\n\n\
         theorem t1 : o.x = Nat.zero := rfl\n",
        "o",
        Says("uses `P` (line 1)"),
        4,
    ),
    (
        "S1-03",
        "structure P where\n  x : Nat\n  y : Nat\n\ndef o : P := ⟨Nat.zero, Nat.zero⟩\n\n\
         theorem t1 : o.x = Nat.zero := rfl\n",
        "t1",
        Says("uses `o` (line 5)"),
        4,
    ),
    // S1-03: Lean accepts.
    (
        "S1-03",
        "structure P where\n  x : Nat\n  y : Nat\n\ndef o : P := ⟨Nat.zero, Nat.zero⟩\n\n\
         theorem t1 : o.x = Nat.zero := rfl\n",
        "o t1",
        NoUser,
        1,
    ),
    // S1-04: Lean accepts both.
    (
        "S1-04",
        "theorem t1 (a b : Nat) (h : Nat.succ a = Nat.succ b) : a = b := Nat.succ.inj h\n\n\
         open Classical in\ntheorem t2 (p : Prop) : p ∨ ¬p := em p\n",
        "t1 t2",
        NoUser,
        1,
    ),
    // S1-05: Lean accepts.
    (
        "S1-05",
        "partial def spin (n : Nat) : Nat := spin n\n",
        "spin",
        NoUser,
        1,
    ),
    // S1-08: Lean accepts `before` (the `mutual` block is the parser's named outcome).
    (
        "S1-08",
        "theorem before (p : Prop) (hp : p) : p := hp\n\nmutual\n  def ping : Nat → Nat\n    | 0 => 0\n    \
         | n + 1 => pong n\n  def pong : Nat → Nat\n    | 0 => 1\n    | n + 1 => ping n\nend\n",
        "before",
        Checked,
        1,
    ),
];

fn elab(src: &str) -> FileElab {
    let (mut env, _) = environment(EnvSetup::Prelude);
    elaborate_source(src, &mut env, &FrontendOptions::default())
}

/// The class of a message: its first line up to the first quoted term or colon.
fn class_of(message: &str) -> String {
    let first = message.lines().next().unwrap_or_default();
    let cut = first.find(['`', ':', '\'']).unwrap_or(first.len());
    first[..cut].trim().to_lowercase()
}

/// The verdict of row `(name, want)` on `file`, `None` when it holds; `lean` gives Lean's
/// message texts inside the declaration's byte range (for `User`).
fn verdict(file: &FileElab, src: &str, name: &str, want: Want, lean: &[String]) -> Option<String> {
    let Some(index) = file.decls.iter().position(|d| {
        d.name.as_deref() == Some(name)
            || d.name
                .as_deref()
                .is_some_and(|n| n.ends_with(&format!(".{name}")))
    }) else {
        return Some(format!("{name}: no such declaration in OxiLean's reading"));
    };
    let decl = &file.decls[index];
    let diags: Vec<_> = file
        .diagnostics
        .iter()
        .filter(|d| d.decl == Some(index))
        .collect();
    let shown = || {
        diags
            .iter()
            .map(|d| {
                format!(
                    "[{:?} {}] {}",
                    d.severity,
                    if d.blame.is_user() { "user" } else { "limit" },
                    d.message
                )
            })
            .collect::<Vec<_>>()
            .join(" | ")
    };
    match want {
        Checked => (decl.status != DeclStatus::Checked || !diags.is_empty()).then(|| {
            format!(
                "{name}: expected checked, got {:?}: {}",
                decl.status,
                shown()
            )
        }),
        Admitted => (!matches!(decl.status, DeclStatus::Admitted(_))
            || diags.iter().any(|d| d.severity == Severity::Error))
        .then(|| {
            format!(
                "{name}: expected admitted without an error, got {:?}: {}",
                decl.status,
                shown()
            )
        }),
        NoUser | Named => diags
            .iter()
            .any(|d| d.severity == Severity::Error && d.blame.is_user())
            .then(|| format!("{name}: charged to the user: {}", shown())),
        Says(words) => {
            let named = decl.status == DeclStatus::Unsupported
                && !diags.iter().any(|d| d.blame.is_user())
                && diags
                    .iter()
                    .any(|d| d.blame.is_limit() && d.message.contains(words));
            (!named).then(|| {
                format!(
                    "{name}: expected unsupported with `{words}`, got {:?}: {}",
                    decl.status,
                    shown()
                )
            })
        }
        User => {
            let user: Vec<_> = diags
                .iter()
                .filter(|d| d.severity == Severity::Error && d.blame.is_user())
                .collect();
            if user.is_empty() {
                return Some(format!("{name}: no user-charged error: {}", shown()));
            }
            let classes: Vec<String> = lean.iter().map(|t| class_of(t)).collect();
            let ok = user.iter().any(|d| classes.contains(&class_of(&d.message)));
            let _ = src;
            (!ok).then(|| {
                format!(
                    "{name}: message class differs from Lean's {classes:?}: {}",
                    shown()
                )
            })
        }
    }
}

/// Lean's error texts inside the byte range of declaration `name` of the records (a command
/// `open … in` has no declaration record: the paragraph of the source that declares `name`).
fn lean_errors(recs: &records::Records, src: &str, name: &str) -> Vec<String> {
    let range = match recs.decls.iter().find(|d| d.name.as_deref() == Some(name)) {
        Some(d) => d.bytes,
        None => {
            let Some(at) = [" ", "\n"]
                .iter()
                .find_map(|pre| src.find(&format!("theorem{pre}{name}")))
            else {
                return Vec::new();
            };
            let end = src[at..].find("\n\n").map_or(src.len(), |e| at + e);
            (at, end)
        }
    };
    recs.msgs
        .iter()
        .filter(|m| m.severity == "error" && range.0 <= m.bytes.0 && m.bytes.0 <= range.1)
        .map(|m| m.text.clone())
        .collect()
}

fn run_rows(max_step: u8) -> Vec<String> {
    let mut out = Vec::new();
    let mut fixtures: Vec<&str> = ROWS.iter().map(|r| r.0).collect();
    fixtures.sort_unstable();
    fixtures.dedup();
    for fixture in fixtures {
        let src = records::source(fixture);
        let recs = records::load(fixture);
        let file = elab(&src);
        for &(_, name, want, step) in ROWS.iter().filter(|r| r.0 == fixture) {
            if step > max_step {
                continue;
            }
            let lean = lean_errors(&recs, &src, name);
            if matches!(want, User | Named) && lean.is_empty() {
                out.push(format!(
                    "{fixture} {name}: the records have no error of Lean here"
                ));
                continue;
            }
            if matches!(want, NoUser | Checked | Says(_) | Admitted) && !lean.is_empty() {
                out.push(format!(
                    "{fixture} {name}: Lean reports an error here: {lean:?}"
                ));
                continue;
            }
            if let Some(v) = verdict(&file, &src, name, want, &lean) {
                out.push(format!("{fixture} step {step}: {v}"));
            }
        }
    }
    for &(class, src, names, want, step) in MINIMA {
        if step > max_step {
            continue;
        }
        let file = elab(src);
        for name in names.split_whitespace() {
            if let Some(v) = verdict(&file, src, name, want, &[]) {
                out.push(format!("{class} step {step}: {v}"));
            }
        }
    }
    out
}

#[test]
fn step_1_rows_hold() {
    let v = run_rows(1);
    assert!(v.is_empty(), "{} rows fail:\n{}", v.len(), v.join("\n"));
}

#[test]
fn step_2_rows_hold() {
    let v = run_rows(2);
    assert!(v.is_empty(), "{} rows fail:\n{}", v.len(), v.join("\n"));
}

#[test]
fn step_3_rows_hold() {
    let v = run_rows(3);
    assert!(v.is_empty(), "{} rows fail:\n{}", v.len(), v.join("\n"));
}

#[test]
fn step_4_rows_hold() {
    let v = run_rows(4);
    assert!(v.is_empty(), "{} rows fail:\n{}", v.len(), v.join("\n"));
}

#[test]
fn step_5_rows_hold() {
    let v = run_rows(5);
    assert!(v.is_empty(), "{} rows fail:\n{}", v.len(), v.join("\n"));
}

#[test]
fn step_6_rows_hold() {
    let v = run_rows(6);
    assert!(v.is_empty(), "{} rows fail:\n{}", v.len(), v.join("\n"));
}

#[test]
fn step_7_rows_hold() {
    let v = run_rows(7);
    assert!(v.is_empty(), "{} rows fail:\n{}", v.len(), v.join("\n"));
}

#[test]
fn step_8_rows_hold() {
    let v = run_rows(8);
    assert!(v.is_empty(), "{} rows fail:\n{}", v.len(), v.join("\n"));
}

#[path = "r3e_acceptance/step7_8.rs"]
mod step7_8;

/// Every goal OxiLean shows in declaration `name` of `fixture`, as `plainGoal` prints it.
fn goals_of(fixture: &str, name: &str) -> Vec<String> {
    let file = elab(&records::source(fixture));
    let Some(decl) = file.decls.iter().find(|d| d.name.as_deref() == Some(name)) else {
        return Vec::new();
    };
    let Some(trace) = &decl.trace else {
        return Vec::new();
    };
    trace
        .steps
        .iter()
        .flat_map(|s| s.goals_before.iter().chain(s.goals_after.iter()))
        .map(|g| {
            let hyps: Vec<String> = g
                .hyps
                .iter()
                .map(|h| format!("{} : {}", h.names.join(" "), h.ty))
                .collect();
            format!(
                "{}{}⊢ {}",
                g.user_name
                    .as_deref()
                    .map_or(String::new(), |u| format!("case {u}\n")),
                hyps.iter().map(|h| format!("{h}\n")).collect::<String>(),
                g.target
            )
        })
        .collect()
}

/// D2 part 2 and 3: after `cases n` / `induction n` on `Nat`, the zero case holds the literal
/// `0` where `n` stood and `Nat.zero` where the user wrote it (Lean's records of
/// `r3e_d2_numerals`: `z8` `h : 0 = Nat.zero ⊢ Nat.zero = 0`), the successor case `m.succ`
/// (Lean prints `m + 1`, a notation through a type class: a stated difference).
#[test]
fn step_5_numeral_goals_are_leans() {
    let has = |fixture: &str, name: &str, want: &str| {
        let goals = goals_of(fixture, name);
        assert!(
            goals.iter().any(|g| g.contains(want)),
            "{fixture} {name}: no goal shows `{want}`:\n{}",
            goals.join("\n--\n")
        );
    };
    has(
        "r3e_d2_numerals",
        "z8",
        "case zero\nh : 0 = Nat.zero\n⊢ Nat.zero = 0",
    );
    has("r3e_d2_numerals", "z6", "case zero\n");
    has("r3e_d2_numerals", "z6", "⊢ P 0");
    has("r3e_d2_numerals", "z7", "⊢ P 0");
    has("r3e_d2_numerals", "z5", "⊢ 0 = 0 ∨ 0 ≠ 0");
    has("r3e_d2_numerals", "zw3", "⊢ m.succ = 0");
    has("r3e_d2_numerals", "z11", "⊢ Nat.zero = 0");
}

/// Decision D3: after `r3e_d3_structure.lean` the environment holds none of the names of its
/// structures and class (nothing of a declaration OxiLean did not elaborate is added).
#[test]
fn the_environment_holds_no_structure_name() {
    let src = records::source("r3e_d3_structure");
    let (mut env, _) = environment(EnvSetup::Prelude);
    let file = elaborate_source(&src, &mut env, &FrontendOptions::default());
    assert!(!file.decls.is_empty());
    let present: Vec<&str> = [
        "Span",
        "Span.mk",
        "Span.lo",
        "Span.hi",
        "Span.rec",
        "Tagged",
        "Tagged.mk",
        "Witness",
        "Wide",
        "Opts",
        "Sized",
        "Sized.size",
        "Dot",
        "Dot.mk",
    ]
    .into_iter()
    .filter(|n| {
        env.contains(&oxilean_kernel::Name::str(*n))
            || env.contains(&oxilean_kernel::Name::from_str(n))
    })
    .collect();
    assert!(present.is_empty(), "added to the environment: {present:?}");
}

#[test]
fn class_of_reads_the_first_words() {
    assert_eq!(class_of("Unknown identifier `x`"), "unknown identifier");
    assert_eq!(class_of("Type mismatch\n  h\nhas type"), "type mismatch");
    assert_eq!(class_of("unsolved goals\np : Prop"), "unsolved goals");
    assert_eq!(
        class_of("Application type mismatch: The argument"),
        "application type mismatch"
    );
}
