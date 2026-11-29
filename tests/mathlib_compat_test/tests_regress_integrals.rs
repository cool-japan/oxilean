//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! Integral and `∂` notations: `∫ᵛ … ∂[B; μ]`, `∫ (x : α) in s, …`, `∂ a`, `∂^{m}`, `∂μ/∂ν`.
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and checks that the normalized text parses
//! to the end of the input.

#[allow(unused_imports)]
use super::corpus::assert_parses;

#[test]
fn vector_measure_integral_bracket_pairing() {
    assert_parses("theorem integral_zero : ∫ᵛ _, 0 ∂[B; μ] = 0 := setToFun_zero _");
    assert_parses("theorem integral_undef (h : ¬ μ.Integrable f) : ∫ᵛ x, f x ∂[B; μ] = 0 := by");
    assert_parses("theorem setIntegral_leftLim_vectorMeasure_eq_sub (hf : BoundedVariationOn f univ) (hg : BoundedVariationOn g univ) : ∫ᵛ x in s, f.leftLim x ∂[B; hg.vectorMeasure] = (hf.bilinear_comp hg B).vectorMeasure s - ∫ᵛ x in s, g.rightLim x ∂[B.flip; hf.vectorMeasure] := by");
    assert_parses("theorem integral_iUnion {ι : Type*} [Countable ι] {s : ι → Set X} (hm : ∀ i, MeasurableSet (s i)) (hd : Pairwise (Disjoint on s)) (hfi : μ.IntegrableOn f (⋃ i, s i)) : ∫ᵛ x in ⋃ n, s n, f x ∂[B; μ] = ∑' n, ∫ᵛ x in s n, f x ∂[B; μ] := (HasSum.tsum_eq (hasSum_setIntegral_iUnion hm hd hfi)).symm");
}

#[test]
fn vector_measure_integral_smul_pairing() {
    assert_parses("theorem integral_prod_smul [CompleteSpace F] {B : E →L[ℝ] F →L[ℝ] H} [IsFiniteMeasure ν.variation] [IsFiniteMeasure μ.variation] {f : X × Y → ℝ} (hf : Integrable f (μ.variation.prod ν.variation)) : ∫ᵛ z, f z ∂•(μ.prod ν B) = ∫ᵛ x, (∫ᵛ y, f (x, y) ∂•ν) ∂[B.flip; μ] := by");
    assert_parses("theorem integral_integral_smul_swap [CompleteSpace E] [CompleteSpace F] ⦃f : X → Y → ℝ⦄ {B : E →L[ℝ] F →L[ℝ] G} (hf : Integrable (uncurry f) (μ.variation.prod ν.variation)) : ∫ᵛ x, ∫ᵛ y, f x y ∂•ν ∂[B.flip; μ] = ∫ᵛ y, ∫ᵛ x, f x y ∂•μ ∂[B; ν] := by");
}

#[test]
fn stieltjes_integral_over_interval() {
    assert_parses("theorem stieltjesIntegral.integral_symm : ∫ˢ x in b..a, f x ∂[B; g] = -∫ˢ x in a..b, f x ∂[B; g] := by");
    assert_parses("theorem HasStieltjesIntegral.stieltjesIntegral_eq (h : HasStieltjesIntegral a b B f g L) : ∫ˢ x in a..b, f x ∂[B; g] = L := by");
}

#[test]
fn set_integral_nested_in_set_integral_body() {
    assert_parses("theorem integral_interval_add_Ioi (ha : IntegrableOn f (Ioi a) μ) (hb : IntegrableOn f (Ioi b) μ) : ∫ (x : ℝ) in a..b, f x ∂μ + ∫ (x : ℝ) in Ioi b, f x ∂μ = ∫ (x : ℝ) in Ioi a, f x ∂μ := by");
    assert_parses("theorem curveIntegral_fun_add (h₁ : CurveIntegrable ω₁ γ) (h₂ : CurveIntegrable ω₂ γ) : ∫ᶜ x in γ, (ω₁ x + ω₂ x) = ∫ᶜ x in γ, ω₁ x + ∫ᶜ x in γ, ω₂ x := curveIntegral_add h₁ h₂");
    assert_parses("theorem integral_posConvolution {f : ℝ → E} {g : ℝ → E'} (hf : IntegrableOn f (Ioi 0) ν) (hg : IntegrableOn g (Ioi 0) μ) (L : E →L[ℝ] E' →L[ℝ] F) : ∫ x : ℝ in Ioi 0, ∫ t : ℝ in 0..x, L (f t) (g (x - t)) ∂ν ∂μ = L (∫ x : ℝ in Ioi 0, f x ∂ν) (∫ x : ℝ in Ioi 0, g x ∂μ) := by");
}

#[test]
fn torus_integral_over_torus() {
    assert_parses("theorem torusIntegral_neg (f : ℂⁿ → E) (c : ℂⁿ) (R : ℝⁿ) : (∯ x in T(c, R), -f x) = -∯ x in T(c, R), f x := by simp [torusIntegral, integral_neg]");
    assert_parses("theorem torusIntegral_succ {f : ℂⁿ⁺¹ → E} {c : ℂⁿ⁺¹} {R : ℝⁿ⁺¹} (hf : TorusIntegrable f c R) : (∯ x in T(c, R), f x) = ∮ x in C(c 0, R 0), ∯ y in T(c ∘ Fin.succ, R ∘ Fin.succ), f (Fin.cons x y) := by");
}

#[test]
fn boundary_and_shadow_prefix() {
    assert_parses("theorem boundary_le : ∂ a ≤ a := inf_le_left");
    assert_parses("theorem boundary_inf (a b : α) : ∂ (a ⊓ b) = ∂ a ⊓ b ⊔ a ⊓ ∂ b := by");
    assert_parses("theorem shadow_empty : ∂ (∅ : Finset (Finset α)) = ∅ := rfl");
    assert_parses("theorem sized_shadow_iff (h : ∅ ∉ 𝒜) : (∂ 𝒜 : Set (Finset α)).Sized r ↔ (𝒜 : Set (Finset α)).Sized (r + 1) := by");
}

#[test]
fn shadow_iterate() {
    assert_parses("theorem kruskal_katona_lovasz_form (hir : i ≤ r) (hrk : r ≤ k) (hkn : k ≤ n) (h₁ : (𝒜 : Set (Finset (Fin n))).Sized r) (h₂ : k.choose r ≤ #𝒜) : k.choose (r - i) ≤ #(∂^[i] 𝒜) := by");
    assert_parses("lemma _root_.Set.Sized.shadow_iterate (h𝒜 : (𝒜 : Set (Finset α)).Sized r) : (∂^[k] 𝒜 : Set (Finset α)).Sized (r - k) := by");
}

#[test]
fn line_derivative_operators() {
    assert_parses("theorem iteratedLineDerivOp_succ_left {n : ℕ} (m : Fin (n + 1) → V) (f : E) : ∂^{m} f = ∂_{m 0} (∂^{tail m} f) := rfl");
    assert_parses("theorem iteratedLineDerivOp_const_eq_iter_lineDerivOp (n : ℕ) (y : V) (f : E) : ∂^{fun (_ : Fin n) ↦ y} f = ∂_{y}^[n] f := by");
    assert_parses("theorem lineDerivOp_left_sum (f : ι → V) (x : E) (s : Finset ι) : ∂_{∑ i ∈ s, f i} x = ∑ i ∈ s, ∂_{f i} x := map_sum (AddMonoidHom.mk' (∂_{·} x) (lineDerivOp_left_add · · x)) f s");
    assert_parses("theorem continuous_iteratedLineDerivOp [ContinuousLineDeriv V E E] {n : ℕ} (m : Fin n → V) : Continuous (∂^{m} : E → E) := by");
}

#[test]
fn radon_nikodym_derivative_quotient() {
    assert_parses("theorem condLExp_of_not_sub_sigma_measurable (hm : mΩ ≤ mΩ₀) (P : Measure[mΩ₀] Ω) [hσ : SigmaFinite (P.trim hm)] {X : Ω → ℝ≥0∞} (hX : ¬Measurable[mΩ] X) : P⁻[X|mΩ] = ∂((P.withDensity X).trim hm)/∂(P.trim hm) := by");
    assert_parses("lemma rnDeriv_gaussianReal (μ : ℝ) (v : ℝ≥0) : ∂(gaussianReal μ v)/∂volume =ₐₛ gaussianPDF μ v := by");
}

#[test]
fn lower_integral_in_head_binder_then_set_integral() {
    assert_parses("theorem exists_pos_setLIntegral_lt_of_measure_lt {f : α → ℝ≥0∞} (h : ∫⁻ x, f x ∂μ ≠ ∞) {ε : ℝ≥0∞} (hε : ε ≠ 0) : ∃ δ > 0, ∀ s, μ s < δ → ∫⁻ x in s, f x ∂μ < ε := sorry");
    assert_parses("theorem exists_setLIntegral_compl_lt {f : α → ℝ≥0∞} (hf : ∫⁻ a, f a ∂μ ≠ ∞) {ε : ℝ≥0∞} (hε : ε ≠ 0) : ∃ s : Set α, MeasurableSet s ∧ μ s < ∞ ∧ ∫⁻ a in sᶜ, f a ∂μ < ε := sorry");
    assert_parses("theorem lintegral_eq_lintegral_of_isPiSystem (h_eq : m0 = MeasurableSpace.generateFrom s) (h_inter : IsPiSystem s) (basic : ∀ t ∈ s, ∫⁻ x in t, f x ∂μ = ∫⁻ x in t, g x ∂μ) (h_univ : ∫⁻ x, f x ∂μ = ∫⁻ x, g x ∂μ) (hf_int : ∫⁻ x, f x ∂μ ≠ ∞) : ∀ t (_ : MeasurableSet t), ∫⁻ x in t, f x ∂μ = ∫⁻ x in t, g x ∂μ := sorry");
}

#[test]
fn applied_measure_ends_before_else() {
    assert_parses("theorem setLIntegral_piecewise (a : α) (g : β → ℝ≥0∞) (t : Set β) : ∫⁻ b in t, g b ∂piecewise hs κ η a = if a ∈ s then ∫⁻ b in t, g b ∂κ a else ∫⁻ b in t, g b ∂η a := sorry");
    assert_parses("theorem setIntegral_piecewise (a : α) (g : β → E) (t : Set β) : ∫ b in t, g b ∂piecewise hs κ η a = if a ∈ s then ∫ b in t, g b ∂κ a else ∫ b in t, g b ∂η a := sorry");
}

#[test]
fn volume_integrand_ends_before_relation() {
    assert_parses("lemma lintegral_betaPDF {α β : ℝ} : ∫⁻ x, betaPDF α β x = ∫⁻ (x : ℝ) in Ioo 0 1, ENNReal.ofReal (1 / beta α β * x ^ (α - 1) * (1 - x) ^ (β - 1)) := sorry");
}

#[test]
fn marginal_lower_integral_over_finset() {
    assert_parses("theorem lmarginal_singleton (f : (∀ i, X i) → ℝ≥0∞) (i : δ) : ∫⋯∫⁻_{i}, f ∂μ = fun x => ∫⁻ xᵢ, f (Function.update x i xᵢ) ∂μ i := sorry");
    assert_parses("theorem lmarginal_union (f : (∀ i, X i) → ℝ≥0∞) (hf : Measurable f) (hst : Disjoint s t) : ∫⋯∫⁻_s ∪ t, f ∂μ = ∫⋯∫⁻_s, ∫⋯∫⁻_t, f ∂μ ∂μ := sorry");
    assert_parses("theorem lmarginal_insert' (f : (∀ i, X i) → ℝ≥0∞) (hf : Measurable f) {i : δ} (hi : i ∉ s) : ∫⋯∫⁻_insert i s, f ∂μ = ∫⋯∫⁻_s, (fun x ↦ ∫⁻ xᵢ, f (Function.update x i xᵢ) ∂μ i) ∂μ := sorry");
}

#[test]
fn ae_binder_measure_is_big_operator() {
    assert_parses("lemma ae_finsetSum_measure_iff {p : α → Prop} {s : Finset ι} {μ : ι → Measure α} : (∀ᵐ x ∂∑ i ∈ s, μ i, p x) ↔ ∀ i ∈ s, ∀ᵐ x ∂μ i, p x := sorry");
}
