//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! New operator symbols and notations (e.g. `↧`, `⋔`, `+-+`, `∗`, `^^`, `!₂[..]`).
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and checks that the normalized text parses
//! to the end of the input.

#[allow(unused_imports)]
use super::corpus::assert_parses;

#[test]
fn carrier_lift_prefix() {
    assert_parses("def lift (s : Fan f) : s.pt ⟶ ↧(∀ j, f j) := ofHom");
    assert_parses("def pointOfClosedPoint : Spec ↧K ⟶ X := Spec.map (residueFieldIsoBase f x hx).hom ≫ X.fromSpecResidueField x");
    assert_parses("def kernelIsoKer {G H : AddCommGrpCat.{u}} (f : G ⟶ H) : kernel f ≅ ↧f.hom.ker where hom := ofHom");
    assert_parses("theorem comul_tensorObj : Coalgebra.comul (R := R) (A := (↧M ⊗ ↧N : CoalgCat R)) = Coalgebra.comul (A := M ⊗[R] N) := by");
    assert_parses("theorem int_hom_ext {G : AddCommGrpCat.{0}} (f g : ↧ℤ ⟶ G) (w : f (1 : ℤ) = g (1 : ℤ)) : f = g := hom_ext (AddMonoidHom.ext_int w)");
}

#[test]
fn pullback_hom_infix() {
    assert_parses("lemma hasLiftingProperty_iff [HasPushouts C] [HasPullbacks C] [MonoidalCategory C] [MonoidalClosed C] {X Y Z : Arrow C} : HasLiftingProperty (X □ Y).hom Z.hom ↔ HasLiftingProperty Y.hom ((.op X) ⋔ Z).hom := ParametrizedAdjunction.hasLiftingProperty_i");
}

#[test]
fn double_caret_infix() {
    assert_parses("theorem Bool.add_eq_xor (b c : Bool) : b + c = (b ^^ c) := rfl");
    assert_parses("lemma schwartz_zippel_sum_degreeOf {n} {p : MvPolynomial (Fin n) R} (hp : p ≠ 0) (S : Fin n → Finset R) : #{x ∈ S ^^ n | eval x p = 0} / ∏ i, (#(S i) : ℚ≥0) ≤ ∑ i, (p.degreeOf i / #(S i) : ℚ≥0) := by");
}

#[test]
fn vector_append_infix() {
    assert_parses("theorem append_cons (a : α) (v : Vector3 α m) (w : Vector3 α n) : (a :: v) +-+ w = a :: v +-+ w := rfl");
}

#[test]
fn kleene_star_postfix_after_closing_bracket() {
    assert_parses("theorem kstar_idem (a : α) : a∗∗ = a∗ := kstar_eq_self.2 ⟨kstar_mul_kstar _, one_le_kstar⟩");
    assert_parses("theorem pumping_lemma [Fintype σ] {x : List α} (hx : x ∈ M.accepts) : ∃ a b c, x = a ++ b ++ c ∧ b ≠ [] ∧ {a} * {b}∗ * {c} ≤ M.accepts := by");
}

#[test]
fn euclidean_vector_literal() {
    assert_parses("lemma dist_eq_one_iff {x₀ y₀ x₁ y₁ : ℝ} : dist !₂[x₀, y₀] !₂[x₁, y₁] = 1 ↔ (x₀ - x₁) ^ 2 + (y₀ - y₁) ^ 2 = 1 := by");
}

#[test]
fn restricted_product_binder() {
    assert_parses("lemma exists_inclusion_eq_of_eventually (h : 𝓕 ≤ 𝓖) {x : Πʳ i, [R i, A i]_[𝓕]} (hx𝓖 : ∀ᶠ i in 𝓖, x i ∈ A i) : ∃ x' : Πʳ i, [R i, A i]_[𝓖], inclusion R A h x' = x := ⟨⟨x.val, hx𝓖⟩, rfl⟩");
}

#[test]
fn type_vec_append_triple_colon() {
    assert_parses("theorem appendFun_inj {α α' : TypeVec n} {β β' : Type*} {f f' : α ⟹ α'} {g g' : β → β'} : (f ::: g : (α ::: β) ⟹ _) = (f' ::: g' : (α ::: β) ⟹ _) → f = f' ∧ g = g' := sorry");
    assert_parses("theorem repeat_eq_append1 {β} {n} (α : TypeVec n) : repeatEq (α ::: β) = splitFun (α := (α ⊗ α) ::: _) (α' := («repeat» n Prop) ::: _) (repeatEq α) (uncurry Eq) := sorry");
}

#[test]
fn symmetric_tensor_power_big_operator() {
    assert_parses(
        "lemma tprod_equiv (e : Perm ι) (f : ι → M) : (⨂ₛ[R] i, f (e i)) = ⨂ₛ[R] i, f i := sorry",
    );
}
