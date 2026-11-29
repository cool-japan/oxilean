//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! Postfix and dotted forms: `→ₛₗ.[σ]`, `n !` after projections, `x⁺.f`, binder predicates over dotted names.
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and checks that the normalized text parses
//! to the end of the input.

use super::corpus::assert_parses;

#[test]
fn semilinear_partial_map_arrow() {
    assert_parses("def toFun' (f : E →ₛₗ.[σ] F) : f.domain → F := f.toFun");
    assert_parses(
        "def toPMap (f : E →ₛₗ[σ] F) (p : Submodule R E) : E →ₛₗ.[σ] F := ⟨p, f.comp p.subtype⟩",
    );
    assert_parses("theorem toFun_eq_coe (f : E →ₛₗ.[σ] F) (x : f.domain) : f.toFun x = f x := rfl");
}

#[test]
fn cdot_function_with_projection() {
    assert_parses("theorem Integrable.of_comp_snd {f : β → E} (hf : Integrable (f ·.2) (μ.prod ν)) (hμ : μ ≠ 0) : Integrable f ν := by simp");
    assert_parses("theorem MeasureTheory.AEStronglyMeasurable.comp_fst_iff [SFinite μ] [SFinite ν] {f : α → X} (hν : ν ≠ 0) : AEStronglyMeasurable (f ·.1) (μ.prod ν) ↔ AEStronglyMeasurable f μ := ⟨(.of_comp_fst · hν), .comp_fst⟩");
}

#[test]
fn forall_not_mem_binder_over_dotted_name() {
    assert_parses("lemma prod_of_injective (e : ι → κ) (he : Injective e) (f : ι → M) (g : κ → M) (h' : ∀ i ∉ Set.range e, g i = 1) (h : ∀ i, f i = g (e i)) : ∏ i, f i = ∏ j, g j := sorry");
    assert_parses("lemma Module.mem_support_iff' : p ∈ Module.support R M ↔ ∃ m : M, ∀ r ∉ p.asIdeal, r • m ≠ 0 := by simp");
    assert_parses("theorem Function.Injective.multipliable_iff {g : γ → β} (hg : Injective g) (hf : ∀ x ∉ Set.range g, f x = 1) : Multipliable (f ∘ g) ↔ Multipliable f := exists_congr fun _ ↦ hg.hasProd_iff hf");
}

#[test]
fn factorial_after_projection() {
    assert_parses(
        "theorem index_normalCore_le_factorial_index : H.normalCore.index ≤ H.index ! := by simp",
    );
    assert_parses("theorem bell_eq (m : Multiset ℕ) : m.bell = m.sum ! / ((m.map fun j ↦ j !).prod * ∏ j ∈ m.toFinset.erase 0, (m.count j)!) := by simp");
    assert_parses("theorem Polynomial.fwdDiff_iter_degree_eq_factorial (P : R[X]) : Δ_[1]^[P.natDegree] P.eval = P.leadingCoeff • P.natDegree ! := funext fun x ↦ by simp");
    assert_parses(
        "theorem length_permsOfList : ∀ l : List α, length (permsOfList l) = l.length ! := sorry",
    );
}

#[test]
fn projection_after_postfix_part_or_nnnorm() {
    assert_parses(
        "lemma logCounting_zero : logCounting f 0 = (divisor f univ)⁺.logCounting := by simp",
    );
    assert_parses("lemma logCounting_top : logCounting f ⊤ = (divisor f univ)⁻.logCounting := rfl");
    assert_parses("lemma truncatedLogCounting_coe : truncatedLogCounting f a₀ = ((divisor (f · - a₀) Set.univ)⁺.truncate₁).logCounting := rfl");
    assert_parses("theorem nnNorm_map_le_sqrt_opNNNorm_mul (f : A →P[ℂ] ℂ) (x : A) : ‖f x‖₊ ≤ ‖(f : A →L[ℂ] ℂ)‖₊.sqrt * ‖f (star x * x)‖₊.sqrt := by simp");
}

#[test]
fn keyword_named_field() {
    assert_parses("lemma OneCocycle.class_eq_iff (γ₁ γ₂ : OneCocycle G U) : γ₁.class = γ₂.class ↔ γ₁.IsCohomologous γ₂ := (equivalence_isCohomologous _ _).quot_mk_eq_iff _ _");
    assert_parses("theorem _root_.SimpleGraph.simpleGraphOfStructure (G : SimpleGraph V) : @simpleGraphOfStructure V G.structure _ = G := by simp");
    assert_parses("def existsCompRepresentativeIso (f : X ⟶ Y) : «exists» f ⋙ representative ≅ representative ⋙ MonoOver.exists f := lowerCompRepresentativeIso _");
}

#[test]
fn projection_chain_in_big_operator_range() {
    assert_parses("theorem edgeDensity_chunk_uniform [Nonempty α] (hU : U ∈ P.parts) (hV : V ∈ P.parts) : (G.edgeDensity U V : ℝ) ^ 2 - ε ^ 5 / ↑25 ≤ (∑ ab ∈ (chunk hP G ε hU).parts.product (chunk hP G ε hV).parts, (G.edgeDensity ab.1 ab.2 : ℝ) ^ 2) / ↑16 ^ #P.parts := by simp");
}
