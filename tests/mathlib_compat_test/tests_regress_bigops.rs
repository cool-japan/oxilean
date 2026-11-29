//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! Big operators and quantifiers whose binder has a type or several groups: `⨁ i : S, …`, `⨁ (i) (j), …`, `∑ x : ∀ i, κ i, …`, `∃ f : ∀ i, s i, …`, `Σ a b, …`.
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and checks that the normalized text parses
//! to the end of the input.

#[allow(unused_imports)]
use super::corpus::assert_parses;

#[test]
fn binder_type_containing_comma_quantifier() {
    assert_parses("theorem bound_of_shell (f : (Π i, E i) →ₘₗ[𝕜] G) {C : ℝ} (hf : ∀ m : ∀ i, E i, (∀ i, ‖m i‖ < ε i) → ‖f m‖ ≤ C * ∏ i, ‖m i‖) (m : ∀ i, E i) : ‖f m‖ ≤ C * ∏ i, ‖m i‖ := bound_of_shell_of_norm_map_coord_zero f");
    assert_parses("theorem mem_prod_list_ofFn {a : α} {s : Fin n → Set α} : a ∈ (List.ofFn s).prod ↔ ∃ f : ∀ i : Fin n, s i, (List.ofFn fun i ↦ (f i : α)).prod = a := by");
    assert_parses("lemma prod_sum {κ : ι → Type*} [∀ i, Fintype (κ i)] (f : ∀ i, κ i → R) : ∏ i, ∑ j, f i j = ∑ x : ∀ i, κ i, ∏ i, f i (x i) := Finset.prod_univ_sum _ _");
    assert_parses("theorem exists_retraction_of_isClosed {s : Set (∀ n, E n)} (hs : IsClosed s) (hne : s.Nonempty) : ∃ f : (∀ n, E n) → ∀ n, E n, (∀ x ∈ s, f x = x) ∧ range f = s ∧ Continuous f := by");
}

#[test]
fn binder_type_containing_sigma_or_exists() {
    assert_parses("def id : ∀ X : Σ i, C i, SigmaHom X X := sorry");
    assert_parses(
        "def chooseX : ∀ l : List α, ∀ _ : ∃ a, a ∈ l ∧ p a, { a // a ∈ l ∧ p a } := sorry",
    );
}

#[test]
fn binder_predicate_or_fun_binder_type_containing_big_operator() {
    assert_parses("theorem finprod_mem_iUnion [Finite ι] {t : ι → Set α} (h : Pairwise (Disjoint on t)) (ht : ∀ i, (t i).Finite) : ∏ᶠ a ∈ ⋃ i : ι, t i, f a = ∏ᶠ i, ∏ᶠ a ∈ t i, f a := by");
    assert_parses("theorem summable_mul_prod_iff_summable_mul_sigma_antidiagonal : (Summable fun x : A × A ↦ f x.1 * g x.2) ↔ Summable fun x : Σ n : A, antidiagonal n ↦ f (x.2 : A × A).1 * g (x.2 : A × A).2 := Finset.HasAntidiagonal.sigmaAntidiagonalEquivProd.summable_iff.symm");
}

#[test]
fn direct_sum_with_typed_or_grouped_binder() {
    assert_parses("def DirectSum.toAddMonoidAlgebra (f : ⨁ _ : ι, M) : AddMonoidAlgebra M ι := .ofCoeff f.toFinsupp");
    assert_parses("def AddMonoidAlgebra.toDirectSum [Semiring M] (f : AddMonoidAlgebra M ι) : ⨁ _ : ι, M := f.coeff.toDFinsupp");
    assert_parses("def sigmaLcurryEquiv : (⨁ i : Σ _, _, δ i.1 i.2) ≃ₗ[R] ⨁ (i) (j), δ i j := DFinsupp.sigmaCurryLEquiv");
    assert_parses("def sigmaUncurry : (⨁ (i) (j), δ i j) →+ ⨁ i : Σ _i, _, δ i.1 i.2 where toFun := DFinsupp.sigmaUncurry");
}

#[test]
fn pi_tensor_product_with_ring_argument() {
    assert_parses(
        "def map : (⨂[R] i, s i) →ₛₗ[σ₁₂] ⨂[R₂] i, t i := lift <| (tprod R₂).compLinearMap f",
    );
    assert_parses("def mapIncl (p : Π i, Submodule R (s i)) : (⨂[R] i, p i) →ₗ[R] ⨂[R] i, s i := map fun (i : ι) ↦ (p i).subtype");
    assert_parses("theorem ofDFinsuppEquiv_tprod_apply (x : Π i, Π₀ j, M i j) (p : Π i, κ i) : ofDFinsuppEquiv (tprod R x) p = ⨂ₜ[R] i, x i (p i) := by");
}

#[test]
fn lexicographic_sigma() {
    assert_parses("theorem lt_def [LT ι] [∀ i, LT (α i)] {a b : Σₗ i, α i} : a < b ↔ a.1 < b.1 ∨ ∃ h : a.1 = b.1, h.rec a.2 < b.2 := Sigma.lex_iff");
}

#[test]
fn product_over_prime_factors() {
    assert_parses("theorem prodPrimeFactors_apply [CommMonoidWithZero R] {f : ℕ → R} {n : ℕ} (hn : n ≠ 0) : ∏ᵖ p ∣ n, f p = ∏ p ∈ n.primeFactors, f p := ite_eq_right hn");
    assert_parses("theorem prodPrimeFactors_add_of_squarefree [CommSemiring R] {f g : ArithmeticFunction R} (hf : IsMultiplicative f) (hg : IsMultiplicative g) {n : ℕ} (hn : Squarefree n) : ∏ᵖ p ∣ n, (f + g) p = (f * g) n := by");
}

#[test]
fn sigma_with_several_binder_names() {
    assert_parses("theorem mem_iff (S : Subgroupoid C) (F : Σ c d, c ⟶ d) : F ∈ S ↔ F.2.2 ∈ S.arrows F.1 F.2.1 := Iff.rfl");
    assert_parses("theorem mem_sInf {s : Set (Subgroupoid C)} {p : Σ c d : C, c ⟶ d} : p ∈ sInf s ↔ ∀ S ∈ s, p ∈ S := mem_sInf_arrows");
    assert_parses("def Perm.slice [DecidableEq α] (n m : ℕ) : (Σ' xs ys : List α, xs ~ ys ∧ ys.Nodup) → Σ' xs ys : List α, xs ~ ys ∧ ys.Nodup := sorry");
}

#[test]
fn sigma_nested_in_binder_type_and_body() {
    assert_parses("def sigmaAssoc {α : Type*} {β : α → Type*} (γ : ∀ a : α, β a → Type*) : (Σ ab : Σ a : α, β a, γ ab.1 ab.2) ≃ Σ a : α, Σ b : β a, γ a b where toFun x := ⟨x.1.1, ⟨x.1.2, x.2⟩⟩");
}

#[test]
fn nested_unique_existence() {
    assert_parses("theorem ExistsUnique.exists₂ {p : α → Sort*} {q : ∀ (x : α) (_ : p x), Prop} (h : ∃! x, ∃! hx : p x, q x hx) : ∃ (x : _) (hx : p x), q x hx := h.exists.imp fun _ hx ↦ hx.exists");
}

#[test]
fn big_operator_inside_binder_group_of_big_operator() {
    assert_parses("theorem hausdorffMeasure_apply (d : ℝ) (s : Set X) : μH[d] s = ⨆ (r : ℝ≥0∞) (_ : 0 < r), ⨅ (t : ℕ → Set X) (_ : s ⊆ ⋃ n, t n) (_ : ∀ n, ediam (t n) ≤ r), ∑' n, ⨆ _ : (t n).Nonempty, ediam (t n) ^ d := mkMetric_apply _ _");
    assert_parses("theorem Finite.biSup_iInf_eq {ι : Type v} {κ : ι → Sort w} [Nonempty (∀ a, κ a)] [Order.Coframe α] {s : Set ι} (hs : s.Finite) {f : ∀ a, κ a → α} : ⨆ a ∈ s, ⨅ b, f a b = ⨅ g : ∀ a, κ a, ⨆ a ∈ s, f a (g a) := hs.biInf_iSup_eq (α := αᵒᵈ)");
}

#[test]
fn big_operator_over_destructuring_pattern() {
    assert_parses("theorem inv_selbergTerms_eq_sum_divisors_moebius_nu {l : ℕ} (hl : Squarefree l) (hnu_nonzero : s.nu l ≠ 0) : (s.selbergTerms l)⁻¹ = ∑ ⟨d, e⟩ ∈ l.divisorsAntidiagonal, (μ d) * (s.nu e)⁻¹ := by");
}

#[test]
fn dfinsupp_with_nested_binder_type() {
    assert_parses("def dfinsuppFamily (f : Π (p : Π i, κ i), (Π i, M i (p i)) →ₘₛₗ[σ] N p) : (Π i, Π₀ j : κ i, M i j) →ₘₛₗ[σ] Π₀ t : Π i, κ i, N t where toFun x := { toFun := fun p => f p (fun i => x i (p i))");
}

/// Guard: a filter binder's type ends at `in` (`∀ᶠ x : ∀ i, α i in pi f, …`); this
/// declaration parsed before and must keep parsing with the nested-type rule.
#[test]
fn filter_binder_type_ends_at_in_keyword() {
    assert_parses("theorem eventually_pi [Finite ι] (hf : ∀ i, ∀ᶠ x in f i, p i x) : ∀ᶠ x : ∀ i, α i in pi f, ∀ i, p i (x i) := eventually_all.2 fun _i => (hf _).eval_pi");
}
