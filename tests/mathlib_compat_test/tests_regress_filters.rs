//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! Filter and measure binders: `∀ᵐ x ∂μ, …`, `∃ᵐ`, `∀ᶠ x in l, …`, `∃ᶠ`.
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and checks that the normalized text parses
//! to the end of the input.

#[allow(unused_imports)]
use super::corpus::assert_parses;
use super::normalize::normalize_lean4_to_oxilean;

/// The `in` / `∂` separator is searched only inside the binder head, so a later
/// `∫ x in s` in the statement is not mistaken for the filter separator.
#[test]
fn filter_separator_inside_binder_head() {
    assert_parses("theorem norm_setIntegral_le_of_norm_le_const_ae {C : ℝ} (hs : μ s < ∞) (hC : ∀ᵐ x ∂μ.restrict s, ‖f x‖ ≤ C) : ‖∫ x in s, f x ∂μ‖ ≤ C * μ.real s := by");
    assert_parses("theorem setIntegral_eq_zero_of_ae_eq_zero (ht_eq : ∀ᵐ x ∂μ, x ∈ t → f x = 0) : ∫ x in t, f x ∂μ = 0 := by");
    assert_parses("theorem ae_tendsto_lintegral_div' {f : α → ℝ≥0∞} (hf : Measurable f) (h'f : (∫⁻ y, f y ∂μ) ≠ ∞) : ∀ᵐ x ∂μ, Tendsto (fun a => (∫⁻ y in a, f y ∂μ) / μ a) (v.filterAt x) (𝓝 (f x)) := by");
}

/// The measure after `∂` is a whole term up to the binder comma:
/// `∂μ.restrict <| Ι a b`, `∂(μ.restrict s)`, and bodies that open new binders.
#[test]
fn ae_measure_term_up_to_binder_comma() {
    assert_parses("theorem norm_integral_le_abs_of_norm_le {g : ℝ → ℝ} (h : ∀ᵐ t ∂μ.restrict <| Ι a b, ‖f t‖ ≤ g t) (hbound : IntervalIntegrable g μ a b) : ‖∫ t in a..b, f t ∂μ‖ ≤ |∫ t in a..b, g t ∂μ| := by");
    assert_parses("theorem exists_eq_const_mul_setIntegral_of_ae_nonneg (hs_conn : IsConnected s) (hf : ContinuousOn f s) (hg : IntegrableOn g s μ) (hg0 : ∀ᵐ x ∂(μ.restrict s), 0 ≤ g x) : ∃ c ∈ s, (∫ x in s, f x * g x ∂μ) = f c * (∫ x in s, g x ∂μ) := by");
    assert_parses("theorem ae_tendsto_average_norm_sub {f : α → E} (hf : LocallyIntegrable f μ) (K : ℝ) : ∀ᵐ x ∂μ, ∀ {ι : Type*} {l : Filter ι} (w : ι → α) (δ : ι → ℝ) (_ : Tendsto δ l (𝓝[>] 0)) (_ : ∀ᶠ j in l, x ∈ closedBall (w j) (K * δ j)), Tendsto (fun j => ⨍ y in closedBall (w j) (δ j), ‖f y - f x‖ ∂μ) l (𝓝 0) := by");
}

/// `∀ᵐ x, p x` without a measure means `ae volume`.
#[test]
fn ae_binder_without_measure() {
    assert_parses("theorem norm_integral_le_of_norm_le_const_ae {a b C : ℝ} {f : ℝ → E} (h : ∀ᵐ x, x ∈ Ι a b → ‖f x‖ ≤ C) : ‖∫ x in a..b, f x‖ ≤ C * |b - a| := by");
    assert_parses("theorem IntervalIntegrable.ae_hasDerivAt_integral {f : ℝ → E} {a b : ℝ} (hf : IntervalIntegrable f volume a b) : ∀ᵐ x, x ∈ uIcc a b → ∀ c ∈ uIcc a b, HasDerivAt (fun x => ∫ (t : ℝ) in c..x, f t) (f x) x := by");
}

/// A binder type that itself opens a binder (`y : ∀ i, α i`) keeps its comma.
#[test]
fn ae_typed_binder_with_pi_type() {
    assert_parses("theorem ae_eval_ne (i : ι) (x : α i) : ∀ᵐ y : ∀ i, α i ∂Measure.pi μ, y i ≠ x := compl_mem_ae_iff.2 (pi_hyperplane μ i x)");
}

/// A filter whose restriction contains nested brackets: `𝓝[[[a, b]] \ {c}] c`.
#[test]
fn filter_with_nested_bracket_restriction() {
    assert_parses("theorem not_intervalIntegrable_of_tendsto_norm_atTop_of_deriv_isBigO_within_sdiff_singleton {f : ℝ → E} {g : ℝ → F} {a b c : ℝ} (hne : a ≠ b) (hc : c ∈ [[a, b]]) (h_deriv : ∀ᶠ x in 𝓝[[[a, b]] \\ {c}] c, DifferentiableAt ℝ f x) (h_infty : Tendsto (fun x => ‖f x‖) (𝓝[[[a, b]] \\ {c}] c) atTop) (hg : deriv f =O[𝓝[[[a, b]] \\ {c}] c] g) : ¬IntervalIntegrable g volume a b := by");
}

/// The filter / measure operand survives as the first argument of the
/// `Filter.Eventually` / `Filter.Frequently` application.
#[test]
fn filter_binders_keep_filter_operand() {
    let ae = normalize_lean4_to_oxilean("theorem t (h : ∀ᵐ x ∂μ.restrict s, f x ≤ C) : True := by");
    assert!(ae.contains("FilterEventually (ae "), "{ae}");
    assert!(ae.contains("restrict s"), "{ae}");
    let freq = normalize_lean4_to_oxilean("theorem t : ∃ᶠ a in ae μ.variation, f a ≠ 0 := by");
    assert!(freq.contains("FilterFrequently (ae "), "{freq}");
    assert!(freq.contains("variation"), "{freq}");
}
