//! Regression tests: operands that a notation carries in brackets, and postfix notations glued to
//! an operand, must survive normalization.
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of the statement is
//! irrelevant) and checks that the normalized text parses and still holds every operand.

use super::corpus::assert_normalizes;

#[test]
fn linear_map_arrow_keeps_ring() {
    assert_normalizes(
        "theorem map_algebraMap_mul (f : A →ₗ[R] B) (a : A) (r : R) : f (algebraMap R A r * a) = algebraMap R B r * f a := sorry",
        &["A  LinearMap (R)  B"],
        &[],
    );
}

#[test]
fn continuous_and_alternating_arrows_keep_operands() {
    assert_normalizes(
        "instance : Star (E →L[𝕜] E) := sorry",
        &["E  ContinuousLinearMap (K_field)  E"],
        &[],
    );
    assert_normalizes(
        "def det : M [⋀^ι]→ₗ[R] R := sorry",
        &["M  AlternatingMap (ι) (R)  R"],
        &[],
    );
}

#[test]
fn tensor_products_keep_ring() {
    assert_normalizes(
        "def elem : S ⊗[R] S := sorry",
        &["S  TensorProd (R)  S"],
        &[],
    );
    assert_normalizes(
        "theorem zero_tmul (n : N) : (0 : M) ⊗ₜ[R] n = 0 := sorry",
        &["(0 : M)  Tmul (R)  n"],
        &[],
    );
}

#[test]
fn landau_relations_keep_filter() {
    assert_normalizes(
        "theorem isBigO_bot : f =O[⊥] g := sorry",
        &["f  IsBigO (Bot)  g"],
        &[],
    );
}

#[test]
fn filter_relations_keep_filter() {
    assert_normalizes(
        "lemma ae_eq_rfl {f : α → β} : f =ᵐ[μ] f := sorry",
        &["f  AEEq (μ)  f"],
        &[],
    );
    assert_normalizes(
        "lemma rfl : s =ᶠ[l] s := sorry",
        &["s  FilterEventualEq (l)  s"],
        &[],
    );
}

#[test]
fn mod_congruences_keep_modulus() {
    assert_normalizes(
        "theorem rfl : a ≡ a [MOD n] := sorry",
        &["a  NatModEq (n)"],
        &[],
    );
    assert_normalizes(
        "theorem rfl : a ≡ a [ZMOD n] := sorry",
        &["a  IntModEq (n)"],
        &[],
    );
}

#[test]
fn instance_subscripts_keep_instance() {
    assert_normalizes(
        "lemma isOpen_mk {p h₁ h₂ h₃} : IsOpen[⟨p, h₁, h₂, h₃⟩] s ↔ p s := sorry",
        &["IsOpen ((p, h1, h2, h3))  s"],
        &[],
    );
    assert_normalizes(
        "theorem measurableSet_top {s : Set α} : MeasurableSet[⊤] s := sorry",
        &["MeasurableSet (Top)  s"],
        &[],
    );
}

#[test]
fn neighbourhood_filters_keep_set() {
    assert_normalizes(
        "theorem self_mem_nhdsWithin {a : α} {s : Set α} : s ∈ 𝓝[s] a := sorry",
        &["NhdsWithin (s)  a"],
        &[],
    );
    assert_normalizes(
        "theorem nhdsNE_neBot (x : α) : NeBot (𝓝[≠] x) := sorry",
        &["NhdsNE  x"],
        &[],
    );
    assert_normalizes(
        "theorem principal_le_nhdsSet : 𝓟 s ≤ 𝓝ˢ s := sorry",
        &["NhdsSet  s"],
        &["Nhdss"],
    );
}

#[test]
fn number_systems_keep_parameter() {
    assert_normalizes("def soln_gen : ℤ_[p] := sorry", &["(PadicInt (p))"], &[]);
    assert_normalizes("def coe : R → ℍ[R] := sorry", &["(Quaternion (R))"], &[]);
    assert_normalizes("instance : Div ℤ[i] := sorry", &["Div GaussianInt"], &[]);
}

#[test]
fn polynomial_rings_keep_coefficients() {
    assert_normalizes("def X : R[X] := sorry", &["(Polynomial R)"], &[]);
    assert_normalizes("def X : R⟦X⟧ := sorry", &["(PowerSeries R)"], &[]);
    assert_normalizes(
        "instance : FloorRing ℤ[ε] := sorry",
        &["(DualNumber Int)"],
        &[],
    );
}

#[test]
fn indexing_keeps_collection_and_index() {
    assert_normalizes(
        "theorem getD_eq_getElem? (i : Fin l.length) : l.getD i d = l[i]?.get (by simp) := sorry",
        &["(SubscriptedOpt l (i))"],
        &[],
    );
    assert_normalizes(
        "theorem getElem_mem {l : List α} {i : ℕ} (h : i < l.length) : l[i]'h ∈ l := sorry",
        &["(Subscripted l (i) (h))"],
        &[],
    );
}

#[test]
fn postfix_notations_apply_to_operand() {
    assert_normalizes("def generator : Cᵒᵖ := sorry", &["(Opposite C)"], &["Cop"]);
    assert_normalizes("def toDual : α ≃ αᵒᵈ := sorry", &["(OrderDual α)"], &[]);
    assert_normalizes(
        "def opMulEquiv : M ≃* Mᵐᵒᵖ := sorry",
        &["(MulOpposite M)"],
        &[],
    );
    assert_normalizes(
        "def unitsNonZeroDivisorsEquiv : M₀⁰ˣ ≃* M₀ˣ := sorry",
        &["(Units (nonZeroDivisors M0))", "(Units M0)"],
        &[],
    );
    assert_normalizes(
        "lemma le_oneLePart (a : α) : a ≤ a⁺ᵐ := sorry",
        &["(OneLePart a)"],
        &[],
    );
}

#[test]
fn matrix_literal_keeps_entries() {
    assert_normalizes(
        "theorem A_one : A 1 = !![2] := sorry",
        &["(Matrix.of MatVec [MatVec [2]])"],
        &["MatLit"],
    );
}

#[test]
fn exterior_power_keeps_ring_and_degree() {
    assert_normalizes(
        "def oneEquiv : ⋀[R]^1 M ≃ₗ[R] M := sorry",
        &["(ExteriorPower (R) (1) (M))  LinearEquiv (R)  M"],
        &[],
    );
}

#[test]
fn smooth_maps_keep_model_and_smoothness() {
    assert_normalizes(
        "def smoothLeftMul : C^∞⟮I, G; I, G⟯ := sorry",
        &["(ContMDiffMap (Infinity) (I) (G) (I) (G))"],
        &[],
    );
    assert_normalizes(
        "def refl : M ≃ₘ^n⟮I, I⟯ M := sorry",
        &["M  Diffeomorph (n) (I) (I)  M"],
        &[],
    );
}

#[test]
fn shift_keeps_degree() {
    assert_normalizes(
        "theorem shift_zero_eq_zero (X Y : C) (n : A) : (0 : X ⟶ Y)⟦n⟧' = (0 : X⟦n⟧ ⟶ Y⟦n⟧) := sorry",
        // `⟦n⟧'` is the shift of a morphism; a bare `X⟦n⟧` is spelled like a Hahn series `R⟦Γ⟧`
        // or a total monoid algebra `R⟦M⟧` (see `white_brackets_without_prime_are_neutral`), so
        // it gets a neutral word.
        &["(ShiftMap (0 : X  ->  Y) (n)) = (0 : (WhiteBracketApp X (n))  ->  (WhiteBracketApp Y (n)))"],
        &[],
    );
}

#[test]
fn field_adjoin_keeps_generator() {
    assert_normalizes(
        "def AdjoinSimple.gen : F⟮α⟯ := sorry",
        // `F⟮α⟯` is spelled like the local Selmer-group notation `K⟮S,n⟯` (see
        // `rational_functions_and_flat_parentheses`): a neutral word that keeps both operands.
        &["(FlatParenApp F (α))"],
        &[],
    );
}

#[test]
fn simplex_boundary_keeps_dimension() {
    assert_normalizes(
        "abbrev ιSigmaBoundary : (∂Δ[d] : SSet) ⟶ sigmaBoundary i d := sorry",
        &["(SSetBoundary (d))"],
        &["List.cons"],
    );
}

#[test]
fn square_root_applies_to_atom() {
    assert_normalizes(
        "lemma coe_toSL2R (z : ℍ) : z.toSL2R = !![√z.im, z.re / √z.im; 0, 1 / √z.im] := sorry",
        &["(Sqrt (z.im))"],
        &["Sqrtz"],
    );
}

#[test]
fn summation_filter_is_kept() {
    assert_normalizes(
        "theorem conj_tsum (f : α → ℂ) : conj (∑'[L] a, f a) = ∑'[L] a, conj (f a) := sorry",
        &["conj (tsum (fun a -> f a) (L)) = tsum (fun a -> conj (f a)) (L)"],
        &[],
    );
}

#[test]
fn structure_subscripts_keep_structure() {
    assert_normalizes(
        "theorem uniformity_eq_aux : 𝓤[instUniformSpaceProd.comap <| addEquiv 𝕜 A] = 𝓤 (Unitization 𝕜 A) := sorry",
        &["UniformityOf (instUniformSpaceProd.comap addEquiv K_field A)"],
        &[],
    );
    assert_normalizes(
        "theorem algebraMap_snd_def (x : K) : (algebraMap K 𝔸[R, K] x).2 = algebraMap K 𝔸ᶠ[R, K] x := sorry",
        &["(AdeleRing (R) (K))", "(FiniteAdeleRing (R) (K))"],
        &["AffineSpacef"],
    );
    assert_normalizes(
        "theorem iteratedDerivedSet_succ : sᵈ[a + 1] = relDerivedSet sᵈ[a] := sorry",
        &[
            "(IteratedDerivedSet s (a + 1))",
            "(IteratedDerivedSet s (a))",
        ],
        &[],
    );
}

#[test]
fn weighted_inner_product_keeps_weight() {
    assert_normalizes(
        "lemma wInner_const_left (a : 𝕜) (f : ι → 𝕜) : ⟪const _ a, f⟫_[𝕜, w] = (∑ i, w i • f i) * conj a := sorry",
        &["(WeightedInner (K_field) (w) (const _ a) (f))"],
        &[],
    );
}

#[test]
fn asymptotic_equivalence_keeps_filter() {
    // `u ~[l] v` (asymptotic equivalence) is spelled like `a ~[R] b` (a pair in a relation, see
    // `tilde_bracket_is_neutral`): a neutral word that keeps the filter.
    assert_normalizes(
        "theorem IsEquivalent.refl : u ~[l] u := sorry",
        &[" : u  TildeBracketRel (l)  u := sorry"],
        &["()"],
    );
}

#[test]
fn conditional_probability_keeps_set_and_sigma_algebra() {
    assert_normalizes(
        "lemma condExpKernel_ae_eq_condExp' {s : Set Ω} (hs : MeasurableSet s) : (fun ω ↦ (condExpKernel μ m ω).real s) =ᵐ[μ] μ⟦s | m ⊓ mΩ⟧ := sorry",
        &["(CondProb μ (s) (m  Inf  mΩ))"],
        &[],
    );
}

#[test]
fn neighbourhood_set_filter_within_keeps_set() {
    assert_normalizes(
        "lemma nhdsSetWithin_empty {s : Set α} : 𝓝ˢ[∅] s = ⊥ := sorry",
        &["NhdsSetWithin (empty_set)  s"],
        &[],
    );
}

#[test]
fn field_adjoin_filtration_keeps_order() {
    assert_normalizes(
        "theorem strictMono_filtration : StrictMono (E⟮<·⟯) := sorry",
        &["(IntermediateFieldAdjoinLT E ( dot ))"],
        &[],
    );
}

#[test]
fn indexing_proof_operand_is_kept() {
    assert_normalizes(
        "lemma getElem_def (v : Vector α n) (i : ℕ) {hi : i < n} : v[i] = v.toList[i]'(by simpa) := sorry",
        &["(Subscripted v (i))", "(Subscripted (v.toList) (i) sorry)"],
        &[],
    );
}

#[test]
fn derivation_postfix_applies_to_operand() {
    assert_normalizes(
        "lemma algEquiv_deriv' (f : R ≃ₐ[A] R') (x : R) : f (x′) = (f x)′ := sorry",
        &["f ((DifferentialDeriv x))", "(DifferentialDeriv (f x))"],
        &[],
    );
}

// Notations with several meanings: a specific word only where the notation's own text decides
// the meaning, a neutral word that keeps head and operands everywhere else.

#[test]
fn tilde_bracket_is_neutral() {
    // `a ~[R] b` is `(a, b) ∈ R` (`Mathlib/Basic/Rel.lean`), not an asymptotic equivalence.
    assert_normalizes(
        "lemma isSeparated_insert' : IsSeparated R (insert x s) ↔ IsSeparated R s ∧ (∀ y ∈ s, x ~[R] y → x = y) ∧ ∀ y ∈ s, y ~[R] x → x = y := sorry",
        &["x  TildeBracketRel (R)  y  ->  x = y", "y  TildeBracketRel (R)  x  ->  x = y"],
        &["AsympEquiv", "RelApp"],
    );
}

#[test]
fn inverse_fourier_transform_is_one_token() {
    assert_normalizes(
        "theorem fourierMultiplierCLM_apply (g : E → 𝕜) (f : 𝓢(E, F)) : fourierMultiplierCLM F g f = 𝓕⁻ (smulLeftCLM F g (𝓕 f)) := sorry",
        &["fourierMultiplierCLM F g f = FourierInv (smulLeftCLM F g (FourierF f)) := sorry"],
        &["NegPart"],
    );
}

#[test]
fn superscript_zero_of_other_notations_is_no_non_zero_divisors() {
    // `A⁰_ f` is `HomogeneousLocalization.Away 𝒜 f` (a neutral word keeps `A` and `f`) and
    // `ℓ⁰(ι, E)` is `lp (fun _ ↦ E) 0` (the text stays as before the pass): the postfix `⁰`
    // (`nonZeroDivisors`) applies to neither.
    assert_normalizes(
        "def carrier : Ideal (A⁰_ f) := sorry",
        &["def carrier : Ideal ((SuperscriptZeroSub A) f) := sorry"],
        &["nonZeroDivisors"],
    );
    // W6: `separate_glued_arguments` puts a space before an application argument glued to
    // the term before it (`ℓ0(α, K_field)` → `ℓ0 (α, K_field)`); Lean's application needs whitespace before each argument.
    // Same reading as before (the head applied to the tuple), every operand kept.
    assert_normalizes(
        "def zeroBasis : Module.Basis α 𝕜 ℓ⁰(α, 𝕜) := sorry",
        &["α K_field ℓ0 (α, K_field) := sorry"],
        &["nonZeroDivisors"],
    );
}

#[test]
fn superscript_plus_is_neutral() {
    // `K⁺` is the maximal real subfield (`NumberField/CMField.lean`), `i⁺` is `Order.succ i`
    // (`FieldTheory/CardinalEmb.lean`): neither is a positive part.
    assert_normalizes(
        "instance isQuadraticExtension : IsQuadraticExtension K⁺ K := sorry",
        &["IsQuadraticExtension (PostfixPlus K) K := sorry"],
        &["PosPart"],
    );
    assert_normalizes(
        "theorem filtration_succ (i : ι) : E⟮<i⁺⟯ = E⟮<i⟯⟮b (φ i)⟯.restrictScalars F := sorry",
        &["(IntermediateFieldAdjoinLT E ((PostfixPlus i))) = (restrictScalars (FlatParenApp (IntermediateFieldAdjoinLT E (i)) (b (φ i)))) F"],
        &["PosPart", "IntermediateFieldAdjoin "],
    );
}

#[test]
fn rational_functions_and_flat_parentheses() {
    // `K⟮X⟯` is `RatFunc K` (`FieldTheory/RatFunc/Defs.lean`); `K⟮S,n⟯` is a Selmer group
    // (`DedekindDomain/SelmerGroup.lean`), spelled like an adjoin `F⟮α, β⟯`: a neutral word.
    assert_normalizes(
        "def jump (f : K⟮X⟯) (x : K) : ℤ := sorry",
        &["f : (RatFunc K)"],
        &["IntermediateFieldAdjoin"],
    );
    assert_normalizes(
        "theorem monotone (hS : S ≤ S') : K⟮S,n⟯ ≤ K⟮S',n⟯ := sorry",
        &["(FlatParenApp K (S) (n)) ≤ (FlatParenApp K (S') (n)) := sorry"],
        &["IntermediateFieldAdjoin"],
    );
}

#[test]
fn white_brackets_without_prime_are_neutral() {
    // `R⟦Γ⟧` here is a Hahn series (`RingTheory/HahnSeries/Basic.lean`), not a shift.
    assert_normalizes(
        "def baseEmbedding : M →ₗ.[K] Lex R⟦FiniteArchimedeanClass M⟧ := sorry",
        &["M  LinearPMap (K)  Lex (WhiteBracketApp R (FiniteArchimedeanClass M)) := sorry"],
        &["Shift"],
    );
}

#[test]
fn double_brackets_are_neutral() {
    // `L[[A]]` is `Language.withConstants L A`, `A[[n]]` is `VertexOperator.ncoeff A n`.
    assert_normalizes(
        "theorem definable_iff_empty_definable_with_params : A.Definable L s ↔ (∅ : Set M).Definable L[[A]] s := sorry",
        &["(DoubleSubscripted L (A)) s"],
        &["List.cons"],
    );
    assert_normalizes(
        "theorem ncoeff_eq_zero_of_lt_order (A : VertexOperator R V) (n : ℤ) (x : V) (h : -n - 1 < HahnSeries.order ((HahnModule.of R).symm (A x))) : (A[[n]]) x = 0 := sorry",
        &["((DoubleSubscripted A (n))) x = 0 := sorry"],
        &["List.cons"],
    );
}

#[test]
fn notations_with_a_meaning_of_their_own() {
    assert_normalizes(
        "def autAdjoinRootXPowSubCHom : rootsOfUnity n K →* (K[n√a] →ₐ[K] K[n√a]) := sorry",
        &["((AdjoinRootXPowSubC K (n) (a))  AlgHom (K)  (AdjoinRootXPowSubC K (n) (a)))"],
        &["Sqrt"],
    );
    assert_normalizes(
        "theorem is_pell_solution_iff_mem_unitary {d : ℤ} {a : ℤ√d} : a.re ^ 2 - d * a.im ^ 2 = 1 ↔ a ∈ unitary (ℤ√d) := sorry",
        &["a : (Zsqrtd d)", "a  Mem  unitary ((Zsqrtd d)) := sorry"],
        &["Sqrt"],
    );
    assert_normalizes(
        "abbrev evalEval (x y : R) (p : R[X][Y]) : R := sorry",
        &["p : (Polynomial (Polynomial R))"],
        &["Subscripted"],
    );
    assert_normalizes(
        "def differentialsSolution : pres.differentialsRelations.Solution Ω[S⁄R] := sorry",
        &["(pres.differentialsRelations.Solution) (KaehlerDifferential (R) (S)) := sorry"],
        &["Subscripted"],
    );
}

#[test]
fn bound_x_in_brackets_is_an_operand() {
    // The declaration binds `X`: `P[X]` is the expectation of `X`, not `Polynomial P`. Where the
    // normalizer sees the whole declaration it writes `h0 : (Subscripted P (X)) = 0` (see
    // `normalize_operands::tests`); where the head is normalized one binder type at a time the
    // binder `{X : Ω → ℝ}` is outside the text of `h0`'s type, and the result is the wrong
    // `(Polynomial P)` (defect class W15). Only what does not depend on that is asserted here.
    assert_normalizes(
        "lemma tendsto_charFun_inv_sqrt_mul_pow {X : Ω → ℝ} (hX : AEMeasurable X P) (h0 : P[X] = 0) (h1 : P[X ^ 2] = 1) (t : ℝ) : Tendsto (fun (n : ℕ) ↦ (charFun (P.map X) ((√n)⁻¹ * t)) ^ n) atTop (𝓝 (exp (- t ^ 2 / 2))) := sorry",
        &["h1 : (Subscripted P (X ^ 2)) = 1"],
        &[],
    );
    // No binder named `X`: the polynomial ring.
    assert_normalizes(
        "def toPoly (P : Cubic R) : R[X] := sorry",
        &["(Polynomial R)"],
        &["Subscripted"],
    );
}

#[test]
fn square_root_takes_the_inverse_after_its_atom() {
    // `Real.sqrt_inv : √x⁻¹ = (√x)⁻¹`: `√x⁻¹` is `√(x⁻¹)`.
    assert_normalizes(
        "theorem sqrt_inv (x : ℝ) : √x⁻¹ = (√x)⁻¹ := sorry",
        &["(Sqrt x Inv ) = ((Sqrt x)) Inv"],
        &[],
    );
    assert_normalizes(
        "theorem Complex.sqrt_I : sqrt (I : ℂ) = √2⁻¹ * (1 + I) := sorry",
        &["sqrt (I : Complex) = (Sqrt 2 Inv ) * (1 + I) := sorry"],
        &[],
    );
}
