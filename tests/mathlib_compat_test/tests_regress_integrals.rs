//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! Integral and `∂` notations: `∫ᵛ … ∂[B; μ]`, `∫ (x : α) in s, …`, `∂ a`, `∂^{m}`, `∂μ/∂ν`.
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and checks that the normalized text parses
//! to the end of the input and keeps the operands of the rewritten notation.

use super::corpus::{assert_lex_error_normalizes, assert_normalizes};

#[test]
fn vector_measure_integral_bracket_pairing() {
    assert_normalizes(
        "theorem integral_zero : ∫ᵛ _, 0 ∂[B; μ] = 0 := setToFun_zero _",
        &["(IntegralVM B μ (fun _ -> 0))"],
        &["∫", "∂"],
    );
    assert_normalizes(
        "theorem integral_undef (h : ¬ μ.Integrable f) : ∫ᵛ x, f x ∂[B; μ] = 0 := by",
        &["(IntegralVM B μ (fun x -> f x))"],
        &["∫", "∂"],
    );
    assert_normalizes(
        "theorem setIntegral_leftLim_vectorMeasure_eq_sub (hf : BoundedVariationOn f univ) (hg : BoundedVariationOn g univ) : ∫ᵛ x in s, f.leftLim x ∂[B; hg.vectorMeasure] = (hf.bilinear_comp hg B).vectorMeasure s - ∫ᵛ x in s, g.rightLim x ∂[B.flip; hf.vectorMeasure] := by",
        &["(SetIntegralVM B (hg.vectorMeasure) s (fun x -> (f.leftLim) x))", "(SetIntegralVM (B.flip) (hf.vectorMeasure) s (fun x -> (g.rightLim) x))"],
        &["∫", "∂"],
    );
    assert_normalizes(
        "theorem integral_iUnion {ι : Type*} [Countable ι] {s : ι → Set X} (hm : ∀ i, MeasurableSet (s i)) (hd : Pairwise (Disjoint on s)) (hfi : μ.IntegrableOn f (⋃ i, s i)) : ∫ᵛ x in ⋃ n, s n, f x ∂[B; μ] = ∑' n, ∫ᵛ x in s n, f x ∂[B; μ] := (HasSum.tsum_eq (hasSum_setIntegral_iUnion hm hd hfi)).symm",
        &["(SetIntegralVM B μ ( BigUnion (fun n -> s n)) (fun x -> f x))", "Tsum (fun n -> (SetIntegralVM B μ (s n) (fun x -> f x)))"],
        &["⋃", "∫"],
    );
}

#[test]
fn vector_measure_integral_smul_pairing() {
    assert_normalizes(
        "theorem integral_prod_smul [CompleteSpace F] {B : E →L[ℝ] F →L[ℝ] H} [IsFiniteMeasure ν.variation] [IsFiniteMeasure μ.variation] {f : X × Y → ℝ} (hf : Integrable f (μ.variation.prod ν.variation)) : ∫ᵛ z, f z ∂•(μ.prod ν B) = ∫ᵛ x, (∫ᵛ y, f (x, y) ∂•ν) ∂[B.flip; μ] := by",
        &["(IntegralVM (lsmul Real Real) (μ.prod ν B) (fun z -> f z))"],
        &["∫"],
    );
    assert_normalizes(
        "theorem integral_integral_smul_swap [CompleteSpace E] [CompleteSpace F] ⦃f : X → Y → ℝ⦄ {B : E →L[ℝ] F →L[ℝ] G} (hf : Integrable (uncurry f) (μ.variation.prod ν.variation)) : ∫ᵛ x, ∫ᵛ y, f x y ∂•ν ∂[B.flip; μ] = ∫ᵛ y, ∫ᵛ x, f x y ∂•μ ∂[B; ν] := by",
        &["(IntegralVM (B.flip) μ (fun x -> (IntegralVM (lsmul Real Real) ν (fun y -> f x y))))", "(IntegralVM B ν (fun y -> (IntegralVM (lsmul Real Real) μ (fun x -> f x y))))"],
        &[],
    );
}

#[test]
fn stieltjes_integral_over_interval() {
    assert_normalizes(
        "theorem stieltjesIntegral.integral_symm : ∫ˢ x in b..a, f x ∂[B; g] = -∫ˢ x in a..b, f x ∂[B; g] := by",
        &["(IntegralStieltjes B g b a (fun x -> f x))", "-(IntegralStieltjes B g a b (fun x -> f x))"],
        &["∫", "∂"],
    );
    assert_normalizes(
        "theorem HasStieltjesIntegral.stieltjesIntegral_eq (h : HasStieltjesIntegral a b B f g L) : ∫ˢ x in a..b, f x ∂[B; g] = L := by",
        &["(IntegralStieltjes B g a b (fun x -> f x))"],
        &["∫", "∂"],
    );
}

#[test]
fn set_integral_nested_in_set_integral_body() {
    assert_normalizes(
        "theorem integral_interval_add_Ioi (ha : IntegrableOn f (Ioi a) μ) (hb : IntegrableOn f (Ioi b) μ) : ∫ (x : ℝ) in a..b, f x ∂μ + ∫ (x : ℝ) in Ioi b, f x ∂μ = ∫ (x : ℝ) in Ioi a, f x ∂μ := by",
        &["(IntervalIntegralM μ a b (fun (x : Real) -> f x)) + (SetIntegralM μ (Ioi b) (fun (x : Real) -> f x))"],
        &["∫", "∂"],
    );
    assert_normalizes(
        "theorem curveIntegral_fun_add (h₁ : CurveIntegrable ω₁ γ) (h₂ : CurveIntegrable ω₂ γ) : ∫ᶜ x in γ, (ω₁ x + ω₂ x) = ∫ᶜ x in γ, ω₁ x + ∫ᶜ x in γ, ω₂ x := curveIntegral_add h₁ h₂",
        &["CurveIntegral γ (fun x -> (ω1 x + ω2 x)", "CurveIntegral γ (fun x -> ω2 x"],
        &["∫"],
    );
    assert_normalizes(
        "theorem integral_posConvolution {f : ℝ → E} {g : ℝ → E'} (hf : IntegrableOn f (Ioi 0) ν) (hg : IntegrableOn g (Ioi 0) μ) (L : E →L[ℝ] E' →L[ℝ] F) : ∫ x : ℝ in Ioi 0, ∫ t : ℝ in 0..x, L (f t) (g (x - t)) ∂ν ∂μ = L (∫ x : ℝ in Ioi 0, f x ∂ν) (∫ x : ℝ in Ioi 0, g x ∂μ) := by",
        &["(SetIntegralM μ (Ioi 0) (fun (x : Real) -> (IntervalIntegralM ν 0 x (fun (t : Real) -> L (f t) (g (x - t))))))", "L (SetIntegralM ν (Ioi 0) (fun (x : Real) -> f x)) (SetIntegralM μ (Ioi 0) (fun (x : Real) -> g x))"],
        &["∫"],
    );
}

#[test]
fn torus_integral_over_torus() {
    // W6: `separate_glued_arguments` puts a space before an application argument glued to
    // the term before it (`T(c, R)` → `T (c, R)`); Lean's application needs whitespace before
    // each argument. Same reading as before (the head applied to the tuple), every operand kept.
    assert_normalizes(
        "theorem torusIntegral_neg (f : ℂⁿ → E) (c : ℂⁿ) (R : ℝⁿ) : (∯ x in T(c, R), -f x) = -∯ x in T(c, R), f x := by simp [torusIntegral, integral_neg]",
        &["( SurfaceIntegral T (c, R) (fun x -> -f x))"],
        &["ⁿ"],
    );
    // W6: the normalizer rewrites `ℂⁿ⁺¹` to `Complex_n_succ¹` and leaves the superscript `¹`. The
    // lexer before W6 glued `¹` into the identifier; Lean's tokenizer does not: a superscript
    // digit is no identifier character (`isIdRest` takes subscripts only), and no token of the
    // environment starts with it. The torus and contour rewrites under test are still checked.
    assert_lex_error_normalizes(
        "theorem torusIntegral_succ {f : ℂⁿ⁺¹ → E} {c : ℂⁿ⁺¹} {R : ℝⁿ⁺¹} (hf : TorusIntegrable f c R) : (∯ x in T(c, R), f x) = ∮ x in C(c 0, R 0), ∯ y in T(c ∘ Fin.succ, R ∘ Fin.succ), f (Fin.cons x y) := by",
        '¹',
        &["( SurfaceIntegral T (c, R) (fun x -> f x))", "ContourIntegral C (c 0, R 0)", "SurfaceIntegral T (c  Compose  (Fin.succ), R  Compose  (Fin.succ)) (fun y -> f (Fin.cons x y)"],
        &["ⁿ", "⁺"],
    );
}

#[test]
fn boundary_and_shadow_prefix() {
    assert_normalizes(
        "theorem boundary_le : ∂ a ≤ a := inf_le_left",
        &["(PartialBoundary a)"],
        &["∂"],
    );
    assert_normalizes(
        "theorem boundary_inf (a b : α) : ∂ (a ⊓ b) = ∂ a ⊓ b ⊔ a ⊓ ∂ b := by",
        &["(PartialBoundary (a  Inf  b)) = (PartialBoundary a)  Inf  b  Sup  a  Inf  (PartialBoundary b)"],
        &["∂", "⊓", "⊔"],
    );
    assert_normalizes(
        "theorem shadow_empty : ∂ (∅ : Finset (Finset α)) = ∅ := rfl",
        &["(PartialBoundary (empty_set : Finset (Finset α)))"],
        &["∂"],
    );
    assert_normalizes(
        "theorem sized_shadow_iff (h : ∅ ∉ 𝒜) : (∂ 𝒜 : Set (Finset α)).Sized r ↔ (𝒜 : Set (Finset α)).Sized (r + 1) := by",
        &["((PartialBoundary 𝒜) : Set (Finset α))"],
        &["∂"],
    );
}

#[test]
fn shadow_iterate() {
    assert_normalizes(
        "theorem kruskal_katona_lovasz_form (hir : i ≤ r) (hrk : r ≤ k) (hkn : k ≤ n) (h₁ : (𝒜 : Set (Finset (Fin n))).Sized r) (h₂ : k.choose r ≤ #𝒜) : k.choose (r - i) ≤ #(∂^[i] 𝒜) := by",
        &["Card (PartialBoundary^", " i ", "𝒜)"],
        &["∂"],
    );
    assert_normalizes(
        "lemma _root_.Set.Sized.shadow_iterate (h𝒜 : (𝒜 : Set (Finset α)).Sized r) : (∂^[k] 𝒜 : Set (Finset α)).Sized (r - k) := by",
        &["(PartialBoundary^", " k ", "𝒜 : Set (Finset α))"],
        &["∂"],
    );
}

#[test]
fn line_derivative_operators() {
    assert_normalizes(
        "theorem iteratedLineDerivOp_succ_left {n : ℕ} (m : Fin (n + 1) → V) (f : E) : ∂^{m} f = ∂_{m 0} (∂^{tail m} f) := rfl",
        &["(IteratedLineDerivOp m) f = (LineDerivOp (m 0)) ((IteratedLineDerivOp (tail m)) f)"],
        &["∂"],
    );
    assert_normalizes(
        "theorem iteratedLineDerivOp_const_eq_iter_lineDerivOp (n : ℕ) (y : V) (f : E) : ∂^{fun (_ : Fin n) ↦ y} f = ∂_{y}^[n] f := by",
        &["(IteratedLineDerivOp (fun (_ : Fin n)  ->  y)) f", "(LineDerivOp y)^", " n "],
        &["∂"],
    );
    assert_normalizes(
        "theorem lineDerivOp_left_sum (f : ι → V) (x : E) (s : Finset ι) : ∂_{∑ i ∈ s, f i} x = ∑ i ∈ s, ∂_{f i} x := map_sum (AddMonoidHom.mk' (∂_{·} x) (lineDerivOp_left_add · · x)) f s",
        &["(LineDerivOp ( BigSum s (fun i -> f i))) x", "BigSum s (fun i -> (LineDerivOp (f i)) x)"],
        &["∂", "∑"],
    );
    assert_normalizes(
        "theorem continuous_iteratedLineDerivOp [ContinuousLineDeriv V E E] {n : ℕ} (m : Fin n → V) : Continuous (∂^{m} : E → E) := by",
        &["(IteratedLineDerivOp m)"],
        &["∂"],
    );
}

#[test]
fn radon_nikodym_derivative_quotient() {
    assert_normalizes(
        "theorem condLExp_of_not_sub_sigma_measurable (hm : mΩ ≤ mΩ₀) (P : Measure[mΩ₀] Ω) [hσ : SigmaFinite (P.trim hm)] {X : Ω → ℝ≥0∞} (hX : ¬Measurable[mΩ] X) : P⁻[X|mΩ] = ∂((P.withDensity X).trim hm)/∂(P.trim hm) := by",
        &["P condExp X mΩ", "(rnDeriv ((trim (P.withDensity X)) hm) (P.trim hm))"],
        &["∂", "⁻["],
    );
    // W6: the normalizer folds the `ₛ` of the Mathlib atom `=ₐₛ` to `s` and leaves `=ₐs`. The
    // lexer before W6 read `ₐs` as an identifier. `ₐ` is a subscript letter (`isSubScriptAlnum`):
    // it may continue an identifier (`isIdRest`) but not start one (`isIdFirst`). Real Lean reads
    // `=ₐ` here as one token (`Init/Guard.lean`, the `guard_expr` specifier `equalA`) and its term
    // parser then rejects it; the core environment leaves command and tactic tokens out (D5), so
    // the lexer stops at `ₐ`. Either way the text is rejected.
    // The `∂μ/∂ν` rewrite under test is still checked on the normalized text.
    assert_lex_error_normalizes(
        "lemma rnDeriv_gaussianReal (μ : ℝ) (v : ℝ≥0) : ∂(gaussianReal μ v)/∂volume =ₐₛ gaussianPDF μ v := by",
        'ₐ',
        &["(rnDeriv (gaussianReal μ v) volume)"],
        &["∂"],
    );
}

#[test]
fn lower_integral_in_head_binder_then_set_integral() {
    assert_normalizes(
        "theorem exists_pos_setLIntegral_lt_of_measure_lt {f : α → ℝ≥0∞} (h : ∫⁻ x, f x ∂μ ≠ ∞) {ε : ℝ≥0∞} (hε : ε ≠ 0) : ∃ δ > 0, ∀ s, μ s < δ → ∫⁻ x in s, f x ∂μ < ε := sorry",
        &["(LIntegralM μ (fun x -> f x))", "(SetLIntegralM μ s (fun x -> f x))"],
        &[],
    );
    assert_normalizes(
        "theorem exists_setLIntegral_compl_lt {f : α → ℝ≥0∞} (hf : ∫⁻ a, f a ∂μ ≠ ∞) {ε : ℝ≥0∞} (hε : ε ≠ 0) : ∃ s : Set α, MeasurableSet s ∧ μ s < ∞ ∧ ∫⁻ a in sᶜ, f a ∂μ < ε := sorry",
        &["(LIntegralM μ (fun a -> f a))", "(SetLIntegralM μ ((Compl s)) (fun a -> f a))"],
        &[],
    );
    assert_normalizes(
        "theorem lintegral_eq_lintegral_of_isPiSystem (h_eq : m0 = MeasurableSpace.generateFrom s) (h_inter : IsPiSystem s) (basic : ∀ t ∈ s, ∫⁻ x in t, f x ∂μ = ∫⁻ x in t, g x ∂μ) (h_univ : ∫⁻ x, f x ∂μ = ∫⁻ x, g x ∂μ) (hf_int : ∫⁻ x, f x ∂μ ≠ ∞) : ∀ t (_ : MeasurableSet t), ∫⁻ x in t, f x ∂μ = ∫⁻ x in t, g x ∂μ := sorry",
        &["(SetLIntegralM μ t (fun x -> f x)) = (SetLIntegralM μ t (fun x -> g x))", "(LIntegralM μ (fun x -> f x)) = (LIntegralM μ (fun x -> g x))"],
        &["∫"],
    );
}

#[test]
fn applied_measure_ends_before_else() {
    assert_normalizes(
        "theorem setLIntegral_piecewise (a : α) (g : β → ℝ≥0∞) (t : Set β) : ∫⁻ b in t, g b ∂piecewise hs κ η a = if a ∈ s then ∫⁻ b in t, g b ∂κ a else ∫⁻ b in t, g b ∂η a := sorry",
        &["(SetLIntegralM (piecewise hs κ η a) t (fun b -> g b))", "(ite (a  Mem  s) (SetLIntegralM (κ a) t (fun b -> g b)) (SetLIntegralM (η a) t (fun b -> g b)))"],
        &[],
    );
    assert_normalizes(
        "theorem setIntegral_piecewise (a : α) (g : β → E) (t : Set β) : ∫ b in t, g b ∂piecewise hs κ η a = if a ∈ s then ∫ b in t, g b ∂κ a else ∫ b in t, g b ∂η a := sorry",
        &["(SetIntegralM (piecewise hs κ η a) t (fun b -> g b))", "(ite (a  Mem  s) (SetIntegralM (κ a) t (fun b -> g b)) (SetIntegralM (η a) t (fun b -> g b)))"],
        &["∫", "∂"],
    );
}

#[test]
fn volume_integrand_ends_before_relation() {
    assert_normalizes(
        "lemma lintegral_betaPDF {α β : ℝ} : ∫⁻ x, betaPDF α β x = ∫⁻ (x : ℝ) in Ioo 0 1, ENNReal.ofReal (1 / beta α β * x ^ (α - 1) * (1 - x) ^ (β - 1)) := sorry",
        &["(LIntegralM volume (fun x -> betaPDF α β x))", "(SetLIntegralM volume (Ioo 0 1) (fun (x : Real) ->"],
        &["∫"],
    );
}

#[test]
fn marginal_lower_integral_over_finset() {
    assert_normalizes(
        "theorem lmarginal_singleton (f : (∀ i, X i) → ℝ≥0∞) (i : δ) : ∫⋯∫⁻_{i}, f ∂μ = fun x => ∫⁻ xᵢ, f (Function.update x i xᵢ) ∂μ i := sorry",
        &["(LMarginal μ (singleton i) f)", "(LIntegralM (μ i) (fun xi -> f (Function.update x i xi)))"],
        &[],
    );
    assert_normalizes(
        "theorem lmarginal_union (f : (∀ i, X i) → ℝ≥0∞) (hf : Measurable f) (hst : Disjoint s t) : ∫⋯∫⁻_s ∪ t, f ∂μ = ∫⋯∫⁻_s, ∫⋯∫⁻_t, f ∂μ ∂μ := sorry",
        &["(LMarginal μ (s  Union  t) f) = (LMarginal μ s (LMarginal μ t f))"],
        &[],
    );
    assert_normalizes(
        "theorem lmarginal_insert' (f : (∀ i, X i) → ℝ≥0∞) (hf : Measurable f) {i : δ} (hi : i ∉ s) : ∫⋯∫⁻_insert i s, f ∂μ = ∫⋯∫⁻_s, (fun x ↦ ∫⁻ xᵢ, f (Function.update x i xᵢ) ∂μ i) ∂μ := sorry",
        &["(LMarginal μ (insert i s) f)", "(LIntegralM (μ i) (fun xi -> f (Function.update x i xi)))"],
        &[],
    );
}

#[test]
fn ae_binder_measure_is_big_operator() {
    assert_normalizes(
        "lemma ae_finsetSum_measure_iff {p : α → Prop} {s : Finset ι} {μ : ι → Measure α} : (∀ᵐ x ∂∑ i ∈ s, μ i, p x) ↔ ∀ i ∈ s, ∀ᵐ x ∂μ i, p x := sorry",
        &["(FilterEventually (ae (BigSum s (fun i -> μ i))) fun (x : _) -> p x)"],
        &["∂", "∑"],
    );
}

/// The upper shadow `∂⁺ 𝒜` (`notation:max "∂⁺ " => Finset.upShadow`) keeps its
/// function word next to the shadow `∂ 𝒜`.
#[test]
fn upper_shadow_prefix() {
    assert_normalizes(
        "lemma shadow_compls : ∂ 𝒜ᶜˢ = (∂⁺ 𝒜)ᶜˢ := sorry",
        &["(PartialBoundary (FinsetCompls 𝒜)) = (FinsetCompls (UpShadow 𝒜))"],
        &["∂", "_succ"],
    );
    assert_normalizes(
        "theorem exists_subset_of_mem_upShadow (hs : s ∈ ∂⁺ 𝒜) : ∃ t ∈ 𝒜, t ⊆ s := sorry",
        &["(hs : s  Mem  UpShadow 𝒜)"],
        &["∂"],
    );
}
