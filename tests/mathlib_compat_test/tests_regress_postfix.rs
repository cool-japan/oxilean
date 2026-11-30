//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! Postfix and dotted forms: `→ₛₗ.[σ]`, `n !` after projections, `x⁺.f`, binder predicates over dotted names.
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and checks that the normalized text parses
//! to the end of the input and keeps the operands of the rewritten notation.

use super::corpus::{assert_lex_error_normalizes, assert_normalizes};

#[test]
fn semilinear_partial_map_arrow() {
    assert_normalizes(
        "def toFun' (f : E →ₛₗ.[σ] F) : f.domain → F := f.toFun",
        &["E  LinearPMap (σ)  F"],
        &["ₛ", "ₗ"],
    );
    assert_normalizes(
        "def toPMap (f : E →ₛₗ[σ] F) (p : Submodule R E) : E →ₛₗ.[σ] F := ⟨p, f.comp p.subtype⟩",
        &["E  SemilinearMap (σ)  F", "E  LinearPMap (σ)  F"],
        &["ₛ", "ₗ"],
    );
    assert_normalizes(
        "theorem toFun_eq_coe (f : E →ₛₗ.[σ] F) (x : f.domain) : f.toFun x = f x := rfl",
        &["E  LinearPMap (σ)  F"],
        &["ₛ", "ₗ"],
    );
}

#[test]
fn cdot_function_with_projection() {
    assert_normalizes(
        "theorem Integrable.of_comp_snd {f : β → E} (hf : Integrable (f ·.2) (μ.prod ν)) (hμ : μ ≠ 0) : Integrable f ν := by simp",
        &["Integrable (fun cdot_arg -> f cdot_arg_snd) (μ.prod ν)"],
        &["·"],
    );
    assert_normalizes(
        "theorem MeasureTheory.AEStronglyMeasurable.comp_fst_iff [SFinite μ] [SFinite ν] {f : α → X} (hν : ν ≠ 0) : AEStronglyMeasurable (f ·.1) (μ.prod ν) ↔ AEStronglyMeasurable f μ := ⟨(.of_comp_fst · hν), .comp_fst⟩",
        &["AEStronglyMeasurable (fun cdot_arg -> f cdot_arg_fst) (μ.prod ν)"],
        &["·"],
    );
}

#[test]
fn forall_not_mem_binder_over_dotted_name() {
    assert_normalizes(
        "lemma prod_of_injective (e : ι → κ) (he : Injective e) (f : ι → M) (g : κ → M) (h' : ∀ i ∉ Set.range e, g i = 1) (h : ∀ i, f i = g (e i)) : ∏ i, f i = ∏ j, g j := sorry",
        &["(h' : ∀ (i : _) (_ : i NotMem (Set.range) e), g i = 1)"],
        &["∏"],
    );
    assert_normalizes(
        "lemma Module.mem_support_iff' : p ∈ Module.support R M ↔ ∃ m : M, ∀ r ∉ p.asIdeal, r • m ≠ 0 := by simp",
        &["(Module.support)"],
        &[],
    );
    assert_normalizes(
        "theorem Function.Injective.multipliable_iff {g : γ → β} (hg : Injective g) (hf : ∀ x ∉ Set.range g, f x = 1) : Multipliable (f ∘ g) ↔ Multipliable f := exists_congr fun _ ↦ hg.hasProd_iff hf",
        &["(Set.range) g"],
        &[],
    );
}

#[test]
fn factorial_after_projection() {
    assert_normalizes(
        "theorem index_normalCore_le_factorial_index : H.normalCore.index ≤ H.index ! := by simp",
        &["(Factorial (H.index))"],
        &["!"],
    );
    assert_normalizes(
        "theorem bell_eq (m : Multiset ℕ) : m.bell = m.sum ! / ((m.map fun j ↦ j !).prod * ∏ j ∈ m.toFinset.erase 0, (m.count j)!) := by simp",
        &["(Factorial (m.sum))", "m.toFinset.erase", "(fun j -> (Factorial (m.count j)))"],
        &["∏"],
    );
    assert_normalizes(
        "theorem Polynomial.fwdDiff_iter_degree_eq_factorial (P : R[X]) : Δ_[1]^[P.natDegree] P.eval = P.leadingCoeff • P.natDegree ! := funext fun x ↦ by simp",
        &["(Factorial (P.natDegree))"],
        &[],
    );
    assert_normalizes(
        "theorem length_permsOfList : ∀ l : List α, length (permsOfList l) = l.length ! := sorry",
        &["(Factorial (l.length))"],
        &["!"],
    );
}

#[test]
fn projection_after_postfix_part_or_nnnorm() {
    assert_normalizes(
        "lemma logCounting_zero : logCounting f 0 = (divisor f univ)⁺.logCounting := by simp",
        // `⁺` is `posPart` here, but local notations make it `Order.succ` or the maximal real
        // subfield elsewhere (see `superscript_plus_is_neutral`): a neutral word.
        &["(logCounting (PostfixPlus (divisor f univ)))"],
        &["⁺"],
    );
    assert_normalizes(
        "lemma logCounting_top : logCounting f ⊤ = (divisor f univ)⁻.logCounting := rfl",
        &["(logCounting (NegPart (divisor f univ)))"],
        &[],
    );
    assert_normalizes(
        "lemma truncatedLogCounting_coe : truncatedLogCounting f a₀ = ((divisor (f · - a₀) Set.univ)⁺.truncate₁).logCounting := rfl",
        &["(PostfixPlus (divisor (f  dot  - a0) (Set.univ)))"],
        &["⁺"],
    );
    assert_normalizes(
        "theorem nnNorm_map_le_sqrt_opNNNorm_mul (f : A →P[ℂ] ℂ) (x : A) : ‖f x‖₊ ≤ ‖(f : A →L[ℂ] ℂ)‖₊.sqrt * ‖f (star x * x)‖₊.sqrt := by simp",
        &["(NNNorm (f x)) ≤ (sqrt (NNNorm (f : A  ContinuousLinearMap (Complex)  Complex)))", "A  PositiveContinuousLinearMap (Complex)  Complex"],
        &["‖"],
    );
}

#[test]
fn keyword_named_field() {
    assert_normalizes(
        "lemma OneCocycle.class_eq_iff (γ₁ γ₂ : OneCocycle G U) : γ₁.class = γ₂.class ↔ γ₁.IsCohomologous γ₂ := (equivalence_isCohomologous _ _).quot_mk_eq_iff _ _",
        &["(γ1.class_) = (γ2.class_)", "(γ1.IsCohomologous) γ2"],
        &[],
    );
    assert_normalizes(
        "theorem _root_.SimpleGraph.simpleGraphOfStructure (G : SimpleGraph V) : @simpleGraphOfStructure V G.structure _ = G := by simp",
        &["simpleGraphOfStructure V (G.structure_) _ = G"],
        &["@"],
    );
    assert_normalizes(
        "def existsCompRepresentativeIso (f : X ⟶ Y) : «exists» f ⋙ representative ≅ representative ⋙ MonoOver.exists f := lowerCompRepresentativeIso _",
        &["CompFunctor  representative", "(MonoOver.exists_) f"],
        &[],
    );
}

#[test]
fn projection_chain_in_big_operator_range() {
    assert_normalizes(
        "theorem edgeDensity_chunk_uniform [Nonempty α] (hU : U ∈ P.parts) (hV : V ∈ P.parts) : (G.edgeDensity U V : ℝ) ^ 2 - ε ^ 5 / ↑25 ≤ (∑ ab ∈ (chunk hP G ε hU).parts.product (chunk hP G ε hV).parts, (G.edgeDensity ab.1 ab.2 : ℝ) ^ 2) / ↑16 ^ #P.parts := by simp",
        &["BigSum (product (parts (chunk hP G ε hU)))", "Card (P.parts)"],
        &[],
    );
}

/// `·.f` inside an anonymous constructor: the lambda scope is the enclosing `(`,
/// not the `⟨ ⟩`, and the constructor keeps its tuple parentheses.
#[test]
fn cdot_projection_inside_anonymous_constructor() {
    assert_normalizes(
        "theorem lift_comp_lift {T : Submonoid M} (hST : S ≤ T) {Q : Type*} [CommMonoid Q] (k : LocalizationMap T Q) {A : Type*} [CommMonoid A] {l : M →* A} (hl : ∀ w : T, IsUnit (l w)) : (k.lift hl).comp (f.lift (map_units k ⟨_, hST ·.property⟩)) = f.lift (hl ⟨_, hST ·.property⟩) := sorry",
        &[
            "(f.lift (fun cdot_arg -> map_units k (_, hST (cdot_arg.property))))",
            "(fun cdot_arg -> hl (_, hST (cdot_arg.property)))",
        ],
        &["·"],
    );
    assert_normalizes(
        "theorem extremalNumber_of_fintypeCard_eq [Fintype V] (hc : card V = n) : extremalNumber n H = sup { G : SimpleGraph V | H.Free G } (#·.edgeFinset) := sorry",
        &["(fun cdot_arg -> Card (cdot_arg.edgeFinset))"],
        &["·"],
    );
}

/// Postfix type notations become applications of their type constructor:
/// `αᵒᵈ`, `Cᵒᵖ`, `αᵐᵒᵖ`, `Rˣ`, `aᶜ`, `sᶜˢ`, `Mᵀ`, `Mᵐ⁰`.
#[test]
fn postfix_type_notations() {
    assert_normalizes(
        "def toDual : α ≃ αᵒᵈ := sorry",
        &["α  Equiv  (OrderDual α)"],
        &["ᵒᵈ"],
    );
    assert_normalizes("def generator : Cᵒᵖ := sorry", &["(Opposite C)"], &["ᵒᵖ"]);
    assert_normalizes(
        "theorem toRingEquiv_opOp : (opOp R A : A ≃+* Aᵐᵒᵖᵐᵒᵖ) = RingEquiv.opOp A := sorry",
        &["(MulOpposite (MulOpposite A))"],
        &["ᵐᵒᵖ"],
    );
    assert_normalizes(
        "lemma inv_mem_units (S : Submonoid M) {x : Mˣ} (h : x ∈ S.units) : x⁻¹ ∈ S.units := sorry",
        &["x : (Units M)"],
        &["ˣ"],
    );
    assert_normalizes(
        "lemma compl_compl : aᶜᶜ = a := sorry",
        &["(Compl (Compl a)) = a"],
        &["ᶜ"],
    );
    assert_normalizes(
        "lemma card_compls : #sᶜˢ = #s := sorry",
        &["Card (FinsetCompls s) = Card s"],
        &["ᶜ"],
    );
    assert_normalizes(
        "theorem transpose_sum [AddCommMonoid α] {ι : Type*} (s : Finset ι) (M : ι → Matrix m n α) : (∑ i ∈ s, M i)ᵀ = ∑ i ∈ s, (M i)ᵀ := sorry",
        &[
            "(Transpose ( BigSum s (fun i -> M i)))",
            "(Transpose (M i))",
        ],
        &["ᵀ"],
    );
    assert_normalizes(
        "lemma exp_log {x : Mᵐ⁰} (hx : x ≠ 0) : exp (log x) = x := sorry",
        &["x : (WithZero (Multiplicative M))"],
        &["ᵐ", "Mm0"],
    );
}

/// `‖x‖₊` and `‖x‖ₑ` become `NNNorm` and `ENorm` applications with the whole
/// operand inside.
#[test]
fn nnnorm_and_enorm() {
    assert_normalizes(
        "theorem eNorm_tmul (x : E) (y : F) : ‖x ⊗ₜ[𝕜] y‖ₑ = ‖x‖ₑ * ‖y‖ₑ := sorry",
        &["(ENorm (x  Tmul (K_field)  y)) = (ENorm x) * (ENorm y)"],
        &["‖", "ₑ"],
    );
    assert_normalizes(
        "lemma nnNorm_two : ‖(2 : ℝ)‖₊ = 2 := sorry",
        &["(NNNorm (2 : Real)) = 2"],
        &["‖", "₊"],
    );
}

/// A postfix notation after a Lie bracket `⁅A, B⁆ᵀ` takes the whole bracket.
#[test]
fn postfix_after_lie_bracket() {
    assert_normalizes(
        "theorem Matrix.lie_transpose (A B : Matrix n n R) : ⁅A, B⁆ᵀ = ⁅Bᵀ, Aᵀ⁆ := sorry",
        &["(Transpose (LieBracket A B)) = (LieBracket (Transpose B) (Transpose A))"],
        &["ᵀ"],
    );
}

/// A postfix mark that ends a longer superscript token or follows an operator symbol is not a
/// postfix notation: `C⋆ᵐᵒᵈ(A, E)` (`WithCStarModule`) is one token, `Σˣ f` a local notation of
/// `ModelTheory/DirectLimit.lean`. The text is left as it is (no `OrderDual`, no `Units`).
#[test]
fn postfix_marks_inside_longer_tokens() {
    // W6: the normalizer folds `ᵐᵒ` of the Mathlib token `C⋆ᵐᵒᵈ(` to `mo` and leaves `moᵈ`. The
    // lexer before W6 glued `ᵈ` into the identifier; Lean's tokenizer does not: a superscript
    // or modifier letter is no identifier character (`isIdFirst` / `isIdRest`), and no token of
    // the environment starts with it. `separate_glued_arguments` also puts a space before the
    // `(` that follows. What this test is about (no `OrderDual`) is still checked.
    assert_lex_error_normalizes(
        "def toCLM : CStarMatrix m n A →ₗ[ℂ] C⋆ᵐᵒᵈ(A, m → A) →L[ℂ] C⋆ᵐᵒᵈ(A, n → A) := sorry",
        'ᵈ',
        &["C Star moᵈ (A, m  ->  A)", "C Star moᵈ (A, n  ->  A)"],
        &["OrderDual"],
    );
    assert_normalizes(
        "abbrev Structure.Sigma.mk (i : ι) (x : G i) : Σˣ f := sorry",
        &["Sigma ˣ f := sorry"],
        &["Units"],
    );
}
