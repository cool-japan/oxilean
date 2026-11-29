//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! Vertical bars and braces: set-builder forms, set literals, `|x|`, restriction bars, the Sheffer stroke.
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and checks that the normalized text parses
//! to the end of the input.

#[allow(unused_imports)]
use super::corpus::assert_parses;

/// `|x|` next to a set-builder separator: the separator must not pair with an abs bar.
#[test]
fn abs_value_inside_set_builder() {
    assert_parses(
        r#"lemma measureReal_abs_gt_le_integral_charFun [IsProbabilityMeasure μ] (hr : 0 < r) : μ.real {x | r < |x|} ≤ 2⁻¹ * r := by"#,
    );
    assert_parses(
        r#"lemma coe_fdo : (↑) '' 𝒟ᵒ = {z : ℂ | 0 < z.im ∧ 1 < ‖z‖ ∧ |z.re| < 1/2} := by"#,
    );
    assert_parses(
        r#"lemma coe_truncatedFundamentalDomain (y : ℝ) : UpperHalfPlane.coe '' truncatedFundamentalDomain y = {z | 0 ≤ z.im ∧ z.im ≤ y ∧ |z.re| ≤ 1 / 2 ∧ 1 ≤ ‖z‖} := by"#,
    );
    assert_parses(
        r#"theorem meas_ge_le_evariance_div_sq {X : Ω → ℝ} (hX : AEStronglyMeasurable X μ) {c : ℝ≥0} (hc : c ≠ 0) : μ {ω | ↑c ≤ |X ω - μ[X]|} ≤ evariance X μ / c ^ 2 := by"#,
    );
}

/// Image set-builder `{ t | binders }` (Mathlib: `{x | ∃ᵉ binders, t = x}`).
#[test]
fn image_set_builder() {
    assert_parses(
        r#"theorem doublyStochastic_eq_convexHull_permMatrix : doublyStochastic R n = convexHull R {σ.permMatrix R | σ : Equiv.Perm n} := by"#,
    );
    assert_parses(
        r#"theorem lieIdeal_oper_eq_span : ⁅I, N⁆ = lieSpan R L { ⁅(x : L), (n : M)⁆ | (x : I) (n : N) } := rfl"#,
    );
    assert_parses(
        r#"theorem closure_mul_self : closure {x * x | x ≠ (0 : R)} = sumNonzeroSq R := by"#,
    );
    assert_parses(
        r#"lemma finite_setOf_mem_weylGroup_apply_sRoot : {w.1 (rl.sRoot i) | (w ∈ rl.weylGroup) (i)}.Finite := by"#,
    );
}

/// Binder-predicate set-builder `{x ≤ c | p x}` (Mathlib: `{x | x ≤ c ∧ p x}`).
#[test]
fn binder_predicate_set_builder() {
    assert_parses(
        r#"theorem exists_sSupIndep_disjoint_sSup_atoms (b c : α) (hbc : b ≤ c) (h : sSup {a ≤ c | IsAtom a} = c) : ∃ s : Set α, sSupIndep s ∧ Disjoint b (sSup s) := by"#,
    );
}

/// A set-builder nested in the body of another set-builder.
#[test]
fn nested_set_builder() {
    assert_parses(
        r#"lemma pairwise_div_notMem_range' (v : ι → G) (f : G →* S) (s : Set ι) (hst : s ⊆ {j | IsMulIndecomposable v {i | 1 < f (v i)} j}) : s.Pairwise fun i j ↦ v i / v j ∉ range v := by"#,
    );
}

/// A norm `‖…‖` whose argument contains a set-builder with another norm.
#[test]
fn norm_around_set_builder() {
    assert_parses(
        r#"theorem MemLp.integral_indicator_norm_ge_le (hf : MemLp f 1 μ) {ε : ℝ≥0∞} (hε : 0 < ε) : ∃ M : ℝ, (∫⁻ x, ‖{ x | M ≤ ‖f x‖₊ }.indicator f x‖₊ ∂μ) ≤ ε := by"#,
    );
}

/// Set literals whose elements carry type ascriptions or are compound terms.
#[test]
fn set_literal_with_typed_elements() {
    assert_parses(
        r#"lemma Finset.Icc_succ_succ (m n : ℕ) : Icc (-(m + 1) : ℤ) (n + 1) = Icc (-m : ℤ) n ∪ {(-(m + 1) : ℤ), (n + 1 : ℤ)} := by"#,
    );
    assert_parses(
        r#"theorem span_sub_intCast_mem_primesOver (hp : ¬ p ∣ exponent θ) {a : ℤ} : span {(p : 𝓞 K), θ - a} ∈ primesOver (span {(p : ℤ)}) (𝓞 K) := by"#,
    );
    assert_parses(
        r#"lemma eq_finset_univ [Fintype G] [DecidableEq G] {x y : G} (hx : x ≠ 1) (hy : y ≠ 1) (hxy : x ≠ y) : {x * y, x, y, (1 : G)} = Finset.univ := by"#,
    );
}

/// A set literal whose element is a big operator: its `,` is not a separator.
#[test]
fn set_literal_with_big_operator() {
    assert_parses(
        r#"theorem prod_span_singleton {ι : Type*} (s : Finset ι) (x : ι → A) : (∏ i ∈ s, span R ({x i} : Set A)) = span R {∏ i ∈ s, x i} := by"#,
    );
    assert_parses(
        r#"theorem integral_cases (f : ℝ → E) (a b) : (∫ x in a..b, f x ∂μ) ∈ ({∫ x in Ι a b, f x ∂μ, -∫ x in Ι a b, f x ∂μ} : Set E) := by"#,
    );
}

/// A singleton whose element contains commas inside brackets.
#[test]
fn singleton_with_bracketed_commas() {
    assert_parses(
        r#"lemma adjoin_id_eq_span_one_union (s : Set 𝕜) : ((StarAlgebra.adjoin 𝕜 {(restrict s (.id 𝕜) : C(s, 𝕜))}) : Set C(s, 𝕜)) = span 𝕜 ({(1 : C(s, 𝕜))} ∪ (adjoin 𝕜 {(restrict s (.id 𝕜) : C(s, 𝕜))})) := by"#,
    );
    assert_parses(
        r#"lemma fundamentalEntourage_ext (t : ℕ) (T : Set (ℕ × ℕ)) : fundamentalEntourage t = T ↔ T = (⋃ i : Icc 0 t, {((i : ℕ), (i : ℕ))}) ∪ Set.Ici (t, t) := by"#,
    );
}

/// The empty collection written `{}` / `{ }`.
#[test]
fn empty_set_literal() {
    assert_parses(
        r#"theorem mem_kleinFour_of_order_two_pow (hα4 : Nat.card α = 4) {g : Perm α} {n : ℕ} (hg : orderOf g ∣ 2 ^ n) : g.cycleType = { } ∨ g.cycleType = {2, 2} := by"#,
    );
    assert_parses(
        r#"lemma Finset.range_zero' {n : ℕ} (pn : NormNum.IsNat n 0) : Finset.range n = {} := by rw [pn.out, Nat.cast_zero, Finset.range_zero]"#,
    );
    assert_parses(
        r#"lemma recursiveIn_empty_iff : RecursiveIn {} f ↔ Partrec f := ⟨fun hf => hf.partrec_of_oracle (Set.forall_mem_empty.mpr ⟨⟩), fun hf => hf.recursiveIn⟩"#,
    );
}

/// Finset cardinality `#s` right after `{` or `¬`.
#[test]
fn card_after_brace_or_negation() {
    assert_parses(
        r#"theorem IsCycle.cycleType {σ : Perm α} (hσ : IsCycle σ) : σ.cycleType = {#σ.support} := cycleType_eq [σ] (mul_one σ) (fun _τ hτ => congr(IsCycle $(List.mem_singleton.mp hτ)).mpr hσ)"#,
    );
    assert_parses(
        r#"theorem IsEquipartition.filter_ne_average_add_one_eq_average (hP : P.IsEquipartition) : {p ∈ P.parts | ¬#p = #s / #P.parts + 1} = {p ∈ P.parts | #p = #s / #P.parts} := by"#,
    );
}

/// Conditional measure / expectation brackets `μ[|s]`, `μ[f | m]`, `μ[|X in t]`.
#[test]
fn conditioning_brackets() {
    assert_parses(
        r#"lemma cond_cond_eq_cond_inter' (hms : MeasurableSet s) (hmt : MeasurableSet t) (hcs : μ s ≠ ∞) : μ[|s][|t] = μ[|s ∩ t] := by"#,
    );
    assert_parses(
        r#"theorem condExp_condExp_of_le {m₁ m₂ m₀ : MeasurableSpace α} {μ : Measure α} (hm₁₂ : m₁ ≤ m₂) (hm₂ : m₂ ≤ m₀) [SigmaFinite (μ.trim hm₂)] : μ[μ[f | m₂] | m₁] =ᵐ[μ] μ[f | m₁] := by"#,
    );
    assert_parses(
        r#"lemma condExp_generateFrom_singleton (hs : MeasurableSet s) {f : Ω → F} (hf : Integrable f μ) : μ[f | generateFrom {s}] =ᵐ[μ.restrict s] fun _ ↦ ∫ x, f x ∂μ[|s] := by"#,
    );
    assert_parses(
        r#"lemma comap_cond {i : Ω' → Ω} (hi : MeasurableEmbedding i) (hs : MeasurableSet s) : comap i μ[|s] = (comap i μ)[|i in s] := by"#,
    );
}

/// A notation of the form `name(a|b)`, e.g. the ramification index `e(p|R)`.
#[test]
fn bar_inside_notation_parens() {
    assert_parses(
        r#"lemma Ideal.ramificationIdx_eq_one_of_isUnramifiedAt {p : Ideal S} [p.IsPrime] [IsUnramifiedAt R p] [EssFiniteType R S] : e(p|R) = 1 := p.ramificationIdx_eq_one R"#,
    );
}

/// Prefix restriction notation `Proj| U` / `Proj.T| U`.
#[test]
fn restriction_bar_notation() {
    assert_parses(r#"def toSpec (f : A) : (Proj.T| pbo f) ⟶ Spec.T A⁰_ f := TopCat.ofHom"#);
    assert_parses(
        r#"lemma toSpec_base_apply_eq_comap {f} (x : Proj| pbo f) : (toSpec 𝒜 f).base x = PrimeSpectrum.comap (mapId 𝒜 (Submonoid.powers_le.mpr x.property)) (closedPoint (AtPrime 𝒜 x.val.asHomogeneousIdeal.toIdeal)) := by"#,
    );
}

/// A local infix `|` operator (the Sheffer stroke).
#[test]
fn infix_bar_operator() {
    assert_parses(r#"lemma ababc : a | (b | (a | (b | c))) = a | (b | c) := by"#);
    assert_parses(r#"lemma abba : a | b | b | a = aᶜ := by"#);
    assert_parses(r#"lemma le_sup_left : a ≤ aᶜ | bᶜ := by"#);
}

/// An implicit `∀ {…}` binder group whose type mentions the identifier `Subtype`.
#[test]
fn quantifier_brace_binder_with_subtype() {
    assert_parses(
        r#"theorem subtype_ext {β : Type*} {p : α → β → Prop} : ∀ {x₀ x₁ : Σ a, Subtype (p a)}, x₀.fst = x₁.fst → (x₀.snd : β) = x₁.snd → x₀ = x₁ := sorry"#,
    );
}
