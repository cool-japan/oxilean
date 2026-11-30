//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! Vertical bars and braces: set-builder forms, set literals, `|x|`, restriction bars, the Sheffer stroke.
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and checks that the normalized text parses
//! to the end of the input and keeps the operands of the rewritten notation.

use super::corpus::assert_normalizes;

/// `|x|` next to a set-builder separator: the separator must not pair with an abs bar.
#[test]
fn abs_value_inside_set_builder() {
    assert_normalizes(
        r#"lemma measureReal_abs_gt_le_integral_charFun [IsProbabilityMeasure μ] (hr : 0 < r) : μ.real {x | r < |x|} ≤ 2⁻¹ * r := by"#,
        &["(SetOf (fun x -> r < (AbsVal x)))"],
        &["|"],
    );
    assert_normalizes(
        r#"lemma coe_fdo : (↑) '' 𝒟ᵒ = {z : ℂ | 0 < z.im ∧ 1 < ‖z‖ ∧ |z.re| < 1/2} := by"#,
        &["(SetOf (fun (z : Complex) -> 0 < (z.im) ∧ 1 < (Norm z) ∧ (AbsVal (z.re)) < 1/2))"],
        &["‖"],
    );
    assert_normalizes(
        r#"lemma coe_truncatedFundamentalDomain (y : ℝ) : UpperHalfPlane.coe '' truncatedFundamentalDomain y = {z | 0 ≤ z.im ∧ z.im ≤ y ∧ |z.re| ≤ 1 / 2 ∧ 1 ≤ ‖z‖} := by"#,
        &["(SetOf (fun z -> 0 ≤ (z.im) ∧ (z.im) ≤ y ∧ (AbsVal (z.re)) ≤ 1 / 2 ∧ 1 ≤ (Norm z)))"],
        &["‖", "|"],
    );
    assert_normalizes(
        r#"theorem meas_ge_le_evariance_div_sq {X : Ω → ℝ} (hX : AEStronglyMeasurable X μ) {c : ℝ≥0} (hc : c ≠ 0) : μ {ω | ↑c ≤ |X ω - μ[X]|} ≤ evariance X μ / c ^ 2 := by"#,
        // The bars only; the rendering of `μ[X]` inside them depends on the pipeline: where the
        // normalizer sees the whole declaration it knows that `X` is bound and writes
        // `(Subscripted μ (X))` (see `normalize_operands::tests`), where the head is normalized
        // one term at a time the binder `{X : Ω → ℝ}` is outside the text and the result is the
        // wrong `(Polynomial μ)` (defect class W15, `h[X]` that is no polynomial ring).
        &[
            "μ (SetOf (fun ω -> coe c ≤ (AbsVal (X ω - (",
            "))) ≤ evariance X μ / c ^ 2",
        ],
        &["|"],
    );
}

/// Image set-builder `{ t | binders }` (Mathlib: `{x | ∃ᵉ binders, t = x}`).
#[test]
fn image_set_builder() {
    assert_normalizes(
        r#"theorem doublyStochastic_eq_convexHull_permMatrix : doublyStochastic R n = convexHull R {σ.permMatrix R | σ : Equiv.Perm n} := by"#,
        &["(SetOf (fun y -> Exists (fun (σ : (Equiv.Perm) n) -> (σ.permMatrix R) = y)))"],
        &["|"],
    );
    assert_normalizes(
        r#"theorem lieIdeal_oper_eq_span : ⁅I, N⁆ = lieSpan R L { ⁅(x : L), (n : M)⁆ | (x : I) (n : N) } := rfl"#,
        &["(LieBracket I N)", "(SetOf (fun y -> Exists (fun (x : I) -> Exists (fun (n : N) -> (LieBracket (x : L) (n : M)) = y))))"],
        &["⁅", "⁆", "|"],
    );
    assert_normalizes(
        r#"theorem closure_mul_self : closure {x * x | x ≠ (0 : R)} = sumNonzeroSq R := by"#,
        &["(SetOf (fun y -> Exists (fun x -> x  !=  (0 : R) ∧ (x * x) = y)))"],
        &["|"],
    );
    assert_normalizes(
        r#"lemma finite_setOf_mem_weylGroup_apply_sRoot : {w.1 (rl.sRoot i) | (w ∈ rl.weylGroup) (i)}.Finite := by"#,
        &["(SetOf (fun y -> Exists (fun w -> w  Mem  (rl.weylGroup) ∧ Exists (fun i -> (w_fst (rl.sRoot i)) = y))))"],
        &["|"],
    );
}

/// Binder-predicate set-builder `{x ≤ c | p x}` (Mathlib: `{x | x ≤ c ∧ p x}`).
#[test]
fn binder_predicate_set_builder() {
    assert_normalizes(
        r#"theorem exists_sSupIndep_disjoint_sSup_atoms (b c : α) (hbc : b ≤ c) (h : sSup {a ≤ c | IsAtom a} = c) : ∃ s : Set α, sSupIndep s ∧ Disjoint b (sSup s) := by"#,
        &["(SetOf (fun a -> a ≤ c ∧ (IsAtom a)))"],
        &["|"],
    );
}

/// A set-builder nested in the body of another set-builder.
#[test]
fn nested_set_builder() {
    assert_normalizes(
        r#"lemma pairwise_div_notMem_range' (v : ι → G) (f : G →* S) (s : Set ι) (hst : s ⊆ {j | IsMulIndecomposable v {i | 1 < f (v i)} j}) : s.Pairwise fun i j ↦ v i / v j ∉ range v := by"#,
        &["(SetOf (fun j -> IsMulIndecomposable v (SetOf (fun i -> 1 < f (v i))) j))"],
        &[],
    );
}

/// A norm `‖…‖` whose argument contains a set-builder with another norm.
#[test]
fn norm_around_set_builder() {
    assert_normalizes(
        r#"theorem MemLp.integral_indicator_norm_ge_le (hf : MemLp f 1 μ) {ε : ℝ≥0∞} (hε : 0 < ε) : ∃ M : ℝ, (∫⁻ x, ‖{ x | M ≤ ‖f x‖₊ }.indicator f x‖₊ ∂μ) ≤ ε := by"#,
        &["(LIntegralM μ (fun x -> (NNNorm ((indicator (SetOf (fun x -> M ≤ (NNNorm (f x))))) f x))))"],
        &[],
    );
}

/// Set literals whose elements carry type ascriptions or are compound terms.
#[test]
fn set_literal_with_typed_elements() {
    assert_normalizes(
        r#"lemma Finset.Icc_succ_succ (m n : ℕ) : Icc (-(m + 1) : ℤ) (n + 1) = Icc (-m : ℤ) n ∪ {(-(m + 1) : ℤ), (n + 1 : ℤ)} := by"#,
        &["(insert (-(m + 1) : Int) (singleton (n + 1 : Int)))"],
        &["{(-", "{(n"],
    );
    assert_normalizes(
        r#"theorem span_sub_intCast_mem_primesOver (hp : ¬ p ∣ exponent θ) {a : ℤ} : span {(p : 𝓞 K), θ - a} ∈ primesOver (span {(p : ℤ)}) (𝓞 K) := by"#,
        &[
            "span (insert (p : 𝓞 K) (singleton (θ - a)))",
            "span (singleton (p : Int))",
        ],
        &["{(p", "{θ"],
    );
    assert_normalizes(
        r#"lemma eq_finset_univ [Fintype G] [DecidableEq G] {x y : G} (hx : x ≠ 1) (hy : y ≠ 1) (hxy : x ≠ y) : {x * y, x, y, (1 : G)} = Finset.univ := by"#,
        &["(insert (x * y) (insert x (insert y (singleton (1 : G)))))"],
        &["{x * y", "{(1"],
    );
}

/// A set literal whose element is a big operator: its `,` is not a separator.
#[test]
fn set_literal_with_big_operator() {
    assert_normalizes(
        r#"theorem prod_span_singleton {ι : Type*} (s : Finset ι) (x : ι → A) : (∏ i ∈ s, span R ({x i} : Set A)) = span R {∏ i ∈ s, x i} := by"#,
        &["( BigProd s (fun i -> span R ((singleton (x i)) : Set A)))"],
        &["∏"],
    );
    assert_normalizes(
        r#"theorem integral_cases (f : ℝ → E) (a b) : (∫ x in a..b, f x ∂μ) ∈ ({∫ x in Ι a b, f x ∂μ, -∫ x in Ι a b, f x ∂μ} : Set E) := by"#,
        &[
            "(IntervalIntegralM μ a b (fun x -> f x))",
            "(SetIntegralM μ (Ι a b) (fun x -> f x))",
        ],
        &["∫"],
    );
}

/// A singleton whose element contains commas inside brackets.
#[test]
fn singleton_with_bracketed_commas() {
    // W6: `separate_glued_arguments` puts a space before an application argument glued to
    // the term before it (`C(s, K_field)` → `C (s, K_field)`); Lean's application needs whitespace before each argument.
    // Same reading as before (the head applied to the tuple), every operand kept.
    assert_normalizes(
        r#"lemma adjoin_id_eq_span_one_union (s : Set 𝕜) : ((StarAlgebra.adjoin 𝕜 {(restrict s (.id 𝕜) : C(s, 𝕜))}) : Set C(s, 𝕜)) = span 𝕜 ({(1 : C(s, 𝕜))} ∪ (adjoin 𝕜 {(restrict s (.id 𝕜) : C(s, 𝕜))})) := by"#,
        &["(StarAlgebra.adjoin K_field (singleton (restrict s (fun x_ -> x_id K_field) : C (s, K_field))))"],
        &["𝕜"],
    );
    assert_normalizes(
        r#"lemma fundamentalEntourage_ext (t : ℕ) (T : Set (ℕ × ℕ)) : fundamentalEntourage t = T ↔ T = (⋃ i : Icc 0 t, {((i : ℕ), (i : ℕ))}) ∪ Set.Ici (t, t) := by"#,
        &[
            "( BigUnion (fun (i : Icc 0 t) -> (singleton ((i : Nat), (i : Nat)))))",
            "Ici",
        ],
        &["⋃"],
    );
}

/// The empty collection written `{}` / `{ }`.
#[test]
fn empty_set_literal() {
    assert_normalizes(
        r#"theorem mem_kleinFour_of_order_two_pow (hα4 : Nat.card α = 4) {g : Perm α} {n : ℕ} (hg : orderOf g ∣ 2 ^ n) : g.cycleType = { } ∨ g.cycleType = {2, 2} := by"#,
        &["(g.cycleType) = empty_set", "(insert 2 (singleton 2))"],
        // Only the set literals: the head keeps its implicit binders where the head binders are
        // kept as written.
        &["= {", "{2"],
    );
    assert_normalizes(
        r#"lemma Finset.range_zero' {n : ℕ} (pn : NormNum.IsNat n 0) : Finset.range n = {} := by rw [pn.out, Nat.cast_zero, Finset.range_zero]"#,
        &["(Finset.range) n = empty_set"],
        &["= {"],
    );
    assert_normalizes(
        r#"lemma recursiveIn_empty_iff : RecursiveIn {} f ↔ Partrec f := ⟨fun hf => hf.partrec_of_oracle (Set.forall_mem_empty.mpr ⟨⟩), fun hf => hf.recursiveIn⟩"#,
        &["RecursiveIn empty_set f"],
        &["RecursiveIn {"],
    );
}

/// Finset cardinality `#s` right after `{` or `¬`.
#[test]
fn card_after_brace_or_negation() {
    assert_normalizes(
        r#"theorem IsCycle.cycleType {σ : Perm α} (hσ : IsCycle σ) : σ.cycleType = {#σ.support} := cycleType_eq [σ] (mul_one σ) (fun _τ hτ => congr(IsCycle $(List.mem_singleton.mp hτ)).mpr hσ)"#,
        &["(singleton (Card (σ.support)))"],
        &["{#", "#"],
    );
    assert_normalizes(
        r#"theorem IsEquipartition.filter_ne_average_add_one_eq_average (hP : P.IsEquipartition) : {p ∈ P.parts | ¬#p = #s / #P.parts + 1} = {p ∈ P.parts | #p = #s / #P.parts} := by"#,
        &["(SetOf (fun p -> p Mem (P.parts) && Not  Card p = Card s / Card (P.parts) + 1))"],
        &["|"],
    );
}

/// Conditional measure / expectation brackets `μ[|s]`, `μ[f | m]`, `μ[|X in t]`.
#[test]
fn conditioning_brackets() {
    assert_normalizes(
        r#"lemma cond_cond_eq_cond_inter' (hms : MeasurableSet s) (hmt : MeasurableSet t) (hcs : μ s ≠ ∞) : μ[|s][|t] = μ[|s ∩ t] := by"#,
        &["(cond (cond μ (s)) (t))", "(cond μ (s  Inter  t))"],
        &["[|"],
    );
    assert_normalizes(
        r#"theorem condExp_condExp_of_le {m₁ m₂ m₀ : MeasurableSpace α} {μ : Measure α} (hm₁₂ : m₁ ≤ m₂) (hm₂ : m₂ ≤ m₀) [SigmaFinite (μ.trim hm₂)] : μ[μ[f | m₂] | m₁] =ᵐ[μ] μ[f | m₁] := by"#,
        &[
            "(condBar μ ((condBar μ (f) (m2))) (m1))",
            "(condBar μ (f) (m1))",
        ],
        &["μ["],
    );
    assert_normalizes(
        r#"lemma condExp_generateFrom_singleton (hs : MeasurableSet s) {f : Ω → F} (hf : Integrable f μ) : μ[f | generateFrom {s}] =ᵐ[μ.restrict s] fun _ ↦ ∫ x, f x ∂μ[|s] := by"#,
        &["(IntegralM (cond μ (s)) (fun x -> f x))"],
        &["∫"],
    );
    assert_normalizes(
        r#"lemma comap_cond {i : Ω' → Ω} (hi : MeasurableEmbedding i) (hs : MeasurableSet s) : comap i μ[|s] = (comap i μ)[|i in s] := by"#,
        &[
            "comap i (cond μ (s))",
            "(cond (comap i μ) (i  Preimage  s))",
        ],
        &["[|"],
    );
}

/// A notation of the form `name(a|b)`, e.g. the ramification index `e(p|R)`.
#[test]
fn bar_inside_notation_parens() {
    assert_normalizes(
        r#"lemma Ideal.ramificationIdx_eq_one_of_isUnramifiedAt {p : Ideal S} [p.IsPrime] [IsUnramifiedAt R p] [EssFiniteType R S] : e(p|R) = 1 := p.ramificationIdx_eq_one R"#,
        &["(e (p) (R)) = 1"],
        &["|"],
    );
}

/// Prefix restriction notation `Proj| U` / `Proj.T| U`.
#[test]
fn restriction_bar_notation() {
    assert_normalizes(
        r#"def toSpec (f : A) : (Proj.T| pbo f) ⟶ Spec.T A⁰_ f := TopCat.ofHom"#,
        &["(Proj.T Restrict pbo f)"],
        &["⁰", "|"],
    );
    assert_normalizes(
        r#"lemma toSpec_base_apply_eq_comap {f} (x : Proj| pbo f) : (toSpec 𝒜 f).base x = PrimeSpectrum.comap (mapId 𝒜 (Submonoid.powers_le.mpr x.property)) (closedPoint (AtPrime 𝒜 x.val.asHomogeneousIdeal.toIdeal)) := by"#,
        &[
            "Restrict pbo f",
            "(PrimeSpectrum.comap)",
            "(Submonoid.powers_le.mpr (x.property))",
        ],
        &["|"],
    );
}

/// A local infix `|` operator (the Sheffer stroke).
#[test]
fn infix_bar_operator() {
    assert_normalizes(
        r#"lemma ababc : a | (b | (a | (b | c))) = a | (b | c) := by"#,
        &["a Stroke (b Stroke (a Stroke (b Stroke c))) = a Stroke (b Stroke c)"],
        &["|"],
    );
    assert_normalizes(
        r#"lemma abba : a | b | b | a = aᶜ := by"#,
        &["a Stroke b Stroke b Stroke a = (Compl a)"],
        &["|"],
    );
    assert_normalizes(
        r#"lemma le_sup_left : a ≤ aᶜ | bᶜ := by"#,
        &["a ≤ (Compl a) Stroke (Compl b)"],
        &["|"],
    );
}

/// An implicit `∀ {…}` binder group whose type mentions the identifier `Subtype`.
#[test]
fn quantifier_brace_binder_with_subtype() {
    assert_normalizes(
        r#"theorem subtype_ext {β : Type*} {p : α → β → Prop} : ∀ {x₀ x₁ : Σ a, Subtype (p a)}, x₀.fst = x₁.fst → (x₀.snd : β) = x₁.snd → x₀ = x₁ := sorry"#,
        &["(x0 x1 : Sigma (fun a -> Subtype (p a)))"],
        &[],
    );
}

/// The Jacobi symbol `J(a | b)` keeps its bar as a separator of the two
/// arguments: no Sheffer stroke is read inside it.
#[test]
fn jacobi_symbol_is_not_a_stroke() {
    assert_normalizes(
        "theorem one_left (b : ℕ) : J(1 | b) = 1 := sorry",
        &["(JacobiSym 1   b) = 1"],
        &["Stroke", "|"],
    );
    assert_normalizes(
        "theorem zero_right (a : ℤ) : J(a | 0) = 1 := sorry",
        &["(JacobiSym a   0) = 1"],
        &["Stroke", "|"],
    );
}

/// `⌊a⌋`, `⌊a⌋₊`, `⌊a⌋ₑ` and the ceilings become applications of their
/// functions; the infix `⌊/⌋` is not a floor.
#[test]
fn floor_and_ceil_brackets() {
    assert_normalizes(
        "theorem map_fract {R : Type*} [Ring R] [LinearOrder R] [FloorRing R] [AddGroup H] [FunLike F R H] [AddConstMapClass F R H 1 b] (f : F) (x : R) : f (Int.fract x) = f x - ⌊x⌋ • b := sorry",
        &["f x - (IntFloor x)  SMul  b"],
        &["⌊", "⌋", "floor_left"],
    );
    // W6: `separate_glued_arguments` puts a space before an application argument glued to
    // the term before it (`ofNat(n)` → `ofNat (n)`); Lean's application needs whitespace before each argument.
    // Same reading as before (the head applied to the parenthesized literal), every operand kept.
    assert_normalizes(
        "lemma floor_add_ofNat (r : ℝ≥0∞) (n : ℕ) [n.AtLeastTwo] : ⌊r + ofNat(n)⌋ₑ = ⌊r⌋ₑ + ofNat(n) := sorry",
        &["(ENatFloor (r + ofNat (n))) = (ENatFloor r) + ofNat (n)"],
        &["⌊", "ₑ"],
    );
    assert_normalizes(
        "theorem floor_pos : 0 < ⌊a⌋₊ ↔ 1 ≤ a := sorry",
        &["0 < (NatFloor a) ↔ 1 ≤ a"],
        &["⌊", "₊"],
    );
    assert_normalizes(
        "lemma ceil_top : ⌈∞⌉ₑ = ⊤ := sorry",
        &["(ENatCeil Infinity) = Top"],
        &["⌈"],
    );
    assert_normalizes(
        "lemma gc_floorDiv_smul (ha : 0 < a) : GaloisConnection (a • · : β → β) (· ⌊/⌋ a) := sorry",
        &["(fun x -> x ", "  a)"],
        &["IntFloor", "NatFloor"],
    );
}
