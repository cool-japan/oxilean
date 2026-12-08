//! Regression tests for the native declaration heads: every kind keeps its
//! head as written — the name with its dots, `_root_`, `«…»` and `.{u}`,
//! each binder group with its bracket, names and default, the instance
//! priority and name — and only the terms in it are normalized.
//!
//! Each test holds real Mathlib4 declarations and names what has to survive
//! (`kept`) and what must not come back (`absent`, mostly the `forall`
//! rendering of the old head route).

use super::corpus::assert_normalizes;

#[test]
fn anonymous_instance_binders_are_kept() {
    assert_normalizes(
        "theorem semiconj [Add G] [Add H] [AddConstMapClass F G H a b] (f : F) : Semiconj f (· + a) (· + b) := sorry",
        &["theorem semiconj [Add G] [Add H] [AddConstMapClass F G H a b] (f : F) : "],
        &["forall (f : F)"],
    );
}

#[test]
fn named_instance_binders_are_kept() {
    assert_normalizes(
        "theorem nontrivial_at (i' : I) [inst : ∀ i, Nonempty (f i)] [Nontrivial (f i')] : Nontrivial (∀ i : I, f i) := sorry",
        &["(i' : I) [inst : ∀ i, Nonempty (f i)] [Nontrivial (f i')] : Nontrivial"],
        &["forall (i' : I)"],
    );
}

#[test]
fn strict_implicit_binders_are_kept() {
    assert_normalizes(
        "lemma spectrum_nonneg_of_nonneg {𝕜 A : Type*} [CommSemiring 𝕜] [PartialOrder 𝕜] [Ring A] [PartialOrder A] [Algebra 𝕜 A] [NonnegSpectrumClass 𝕜 A] ⦃a : A⦄ (ha : 0 ≤ a) ⦃x : 𝕜⦄ (hx : x ∈ spectrum 𝕜 a) : 0 ≤ x := sorry",
        &["{K_field A : Type}", "[Algebra K_field A]", "⦃a : A⦄", "⦃x : K_field⦄"],
        &["{{", "forall"],
    );
}

#[test]
fn untyped_and_bare_binders_are_kept() {
    assert_normalizes(
        "theorem map_disjUnion {f : α ↪ β} (s₁ s₂ : Finset α) (h) (h' := (disjoint_map _).mpr h) : (s₁.disjUnion s₂ h).map f = (s₁.map f).disjUnion (s₂.map f) h' := sorry",
        &["(s1 s2 : Finset α) (h) (h' := "],
        &["(h : _)"],
    );
    assert_normalizes(
        "abbrev Writer ω := sorry",
        &["abbrev Writer ω := sorry"],
        &["fun"],
    );
}

#[test]
fn term_default_is_kept_and_tactic_default_is_sorry() {
    assert_normalizes(
        "def mapAsyncChunked {α β} (f : α → β) (xs : List α) (chunk_size := 1024) : List β := sorry",
        &["{α β} (f : α  ->  β) (xs : List α) (chunk_size := 1024) : List β"],
        &[],
    );
    assert_normalizes(
        "theorem subtypePerm_one (p : α → Prop) (h := fun _ => Iff.rfl) : @subtypePerm α p 1 h = 1 := sorry",
        &["(h := fun _ -> ", "Iff.rfl"],
        &[],
    );
    assert_normalizes(
        "lemma StarOrderedRing.nonneg_iff_spectrum_nonneg [NonnegSpectrumClass R A] (a : A) (ha : p a := by cfc_tac) : 0 ≤ a ↔ ∀ x ∈ spectrum R a, 0 ≤ x := sorry",
        &["[NonnegSpectrumClass R A] (a : A) (ha : p a := sorry) : "],
        &["cfc_tac"],
    );
}

#[test]
fn names_keep_dots_root_quotes_keywords_and_universes() {
    assert_normalizes(
        "theorem _root_.Algebra.forall_mem_adjoin_smul_eq_self_iff (S : Set A) {M : Type*} [Monoid M] [MulSemiringAction M A] [SMulCommClass M R A] (m : M) : (∀ x ∈ adjoin R S, m • x = x) ↔ (∀ x ∈ S, m • x = x) := sorry",
        &["theorem _root_.Algebra.forall_mem_adjoin_smul_eq_self_iff (S : Set A) {M : Type} [Monoid M]"],
        &["Algebra_forall"],
    );
    assert_normalizes(
        "theorem Monic.def : Monic p ↔ leadingCoeff p = 1 := sorry",
        &["theorem Monic.def : "],
        &["Monic_def"],
    );
    assert_normalizes(
        "lemma «exists» : ∃ p, CharP R p := sorry",
        &["lemma «exists» : "],
        &["reserved_exists"],
    );
    assert_normalizes(
        "theorem rank_real_complex'.{u} : Cardinal.lift.{u} (Module.rank ℝ ℂ) = 2 := sorry",
        &["theorem rank_real_complex'.{u} : "],
        &[],
    );
}

#[test]
fn example_keeps_its_binders() {
    assert_normalizes(
        "example (G : Type) [Group G] (S : Subgroup G) : Set G := sorry",
        &["example (G : Type) [Group G] (S : Subgroup G) : Set G := sorry"],
        &["forall"],
    );
}

#[test]
fn instance_priority_name_and_binders_are_kept() {
    assert_normalizes(
        "instance (priority := 900) ofSubsemiring (S : C) : Algebra S A := sorry",
        &["instance (priority := 900) ofSubsemiring (S : C) : Algebra S A := sorry"],
        &["forall"],
    );
    assert_normalizes(
        "instance (priority := 100) Prop.countable (p : Prop) : Countable p := sorry",
        &["instance (priority := 100) Prop.countable (p : Prop) : Countable p"],
        &["Prop_countable"],
    );
}

#[test]
fn opaque_and_def_heads() {
    assert_normalizes(
        "opaque SubsetElabAux.{u} {α : Type u} : α → α → Prop",
        &["opaque SubsetElabAux.{u} {α : Type u} : α  ->  α  ->  Prop"],
        &[":= sorry"],
    );
    assert_normalizes(
        "def SimpContFract [One α] := sorry",
        &["def SimpContFract [One α] := sorry"],
        &[],
    );
}

#[test]
fn alias_names_keep_their_dots() {
    assert_normalizes(
        "alias Prop.exists_iff := Prop.exists",
        &["alias Prop.exists_iff := Prop.exists"],
        &[],
    );
    assert_normalizes(
        "alias ⟨And.rotate, _⟩ := and_rotate",
        &["alias ⟨And.rotate, _⟩ := and_rotate"],
        &["And_rotate"],
    );
}

#[test]
fn strict_implicit_field_binders_are_kept() {
    assert_normalizes(
        "structure Submodule (M : SheafOfModules.{v} R) extends M.val.Submodule where (isSheaf ⦃X : Cᵒᵖ⦄ (s : M.val.obj X) : toSubmodule.toSubfunctor.sieveOfSection s ∈ J X.unop → s ∈ toSubmodule.obj X)",
        &["(isSheaf ⦃X : (Opposite C)⦄ (s : "],
        &["{{"],
    );
}

#[test]
fn anonymous_instance_binder_with_a_typed_fun_is_one_class_term() {
    // A colon inside an anonymous instance binder belongs to the class term
    // (`fun x : M₀ ↦ …`), not to a list of binder names before it.
    assert_normalizes(
        "instance one (M₀ N₀ : Type*) [MulZeroOneClass M₀] [MulZeroOneClass N₀] [DecidablePred fun x : M₀ ↦ x = 0] [Nontrivial M₀] [NoZeroDivisors M₀] : One (M₀ →*₀ N₀) := sorry",
        &["[DecidablePred fun (x : M0) ", "x = 0] [Nontrivial M0]"],
        &["[DecidablePred fun x : M0"],
    );
    assert_normalizes(
        "theorem gcd_eq_gcd_filter_ne_zero [DecidablePred fun x : β ↦ f x = 0] : s.gcd f = {x ∈ s | f x ≠ 0}.gcd f := sorry",
        &["theorem gcd_eq_gcd_filter_ne_zero [DecidablePred fun (x : β) "],
        &["fun x : β"],
    );
}
