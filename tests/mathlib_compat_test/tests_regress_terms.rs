//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! Term syntax inside statements: pattern lambdas, nested `if`, `calc`, `show … by`, `do` blocks, `return`, `==`, keyword-named fields.
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and checks that the normalized text parses
//! to the end of the input.

#[allow(unused_imports)]
use super::corpus::assert_parses;

#[test]
fn untyped_implicit_binders_in_forall_list() {
    assert_parses("theorem forall₂_take : ∀ (n) {l₁ l₂}, Forall₂ R l₁ l₂ → Forall₂ R (take n l₁) (take n l₂) := sorry");
    assert_parses("lemma shiftLeft_sub : ∀ (m : Nat) {n k}, k ≤ n → m <<< (n - k) = (m <<< n) >>> k := fun _ _ _ hk => by simp only [← shiftLeft'_false, shiftLeft'_sub false _ hk]");
    assert_parses("theorem Bounded.dual : ∀ {t : Ordnode α} {o₁ o₂}, Bounded t o₁ o₂ → @Bounded αᵒᵈ _ (dual t) o₂ o₁ := sorry");
    assert_parses("theorem Step.diamond_aux : ∀ {L₁ L₂ L₃ L₄ : List (α × Bool)} {x1 b1 x2 b2}, L₁ ++ (x1, b1) :: (x1, !b1) :: L₂ = L₃ ++ (x2, b2) :: (x2, !b2) :: L₄ → L₁ ++ L₂ = L₃ ++ L₄ ∨ ∃ L₅, Red.Step (L₁ ++ L₂) L₅ ∧ Red.Step (L₃ ++ L₄) L₅ := sorry");
}

#[test]
fn nested_if_then_else() {
    assert_parses("theorem cpow_def (x y : ℂ) : x ^ y = if x = 0 then if y = 0 then 1 else 0 else exp (log x * y) := rfl");
    assert_parses("lemma map_piecewise_sub_map_piecewise [LinearOrder ι] (a b v : (i : ι) → M i) (s : Finset ι) : f (s.piecewise a v) - f (s.piecewise b v) = ∑ i ∈ s, f fun j ↦ if j ∈ s then if j < i then a j else if j = i then a j - b j else b j else v j := by");
    assert_parses("lemma bernoulliMeasure_apply (p : I) {s : Set X} (hs : MeasurableSet s) [DecidablePred (· ∈ s)] : Ber(x, y, p) s = if x ∈ s then if y ∈ s then (1 : ℝ≥0∞) else toNNReal p else if y ∈ s then toNNReal (σ p) else 0 := by");
    assert_parses("theorem rpow_def_of_nonneg {x : ℝ} (hx : 0 ≤ x) (y : ℝ) : x ^ y = if x = 0 then if y = 0 then 1 else 0 else exp (log x * y) := by");
}

#[test]
fn show_by_inside_statement() {
    assert_parses("def kernel.ofCompIso [HasKernel f] {Z : C} (l : X ⟶ Z) (i : Z ≅ Y) (h : l ≫ i.hom = f) : IsLimit (KernelFork.ofι (kernel.ι f) <| show kernel.ι f ≫ l = 0 by simp [← i.comp_inv_eq.2 h.symm]) := IsKernel.ofCompIso f l i h <| limit.isLimit _");
    assert_parses("def IsCokernel.cokernelIso {Z : C} (l : Y ⟶ Z) {s : CokernelCofork f} (hs : IsColimit s) (i : s.pt ≅ Z) (h : Cofork.π s ≫ i.hom = l) : IsColimit (CokernelCofork.ofπ l <| show f ≫ l = 0 by simp [← h]) := IsColimit.ofIsoColimit hs <| sorry");
    assert_parses("theorem lift_apply_mk' (f : c.Quotient →* P) : (c.lift (f.comp c.mk') fun x y h => show f ↑x = f ↑y by rw [c.eq.2 h]) = f := by");
}

/// `f "x" <| ∀ x, p`: the normalizer drops the `<|`, and a `∀` right after a
/// string literal is then a bare argument, which Lean (and the parser) do not
/// accept at `lead` precedence; it is put in parentheses.
#[test]
fn forall_after_string_argument() {
    assert_parses("instance Injective.testable (f : α → β) [I : Testable (NamedBinder \"x\" <| ∀ x : α, NamedBinder \"y\" <| ∀ y : α, NamedBinder \"H\" <| f x = f y → x = y)] : Testable (Injective f) := sorry");
}

#[test]
fn boolean_equality_operator() {
    assert_parses("theorem not_beq_of_ne {α : Type*} [BEq α] [LawfulBEq α] {a b : α} (ne : a ≠ b) : ¬(a == b) := fun h => ne (eq_of_beq h)");
    assert_parses("theorem Injective.beq_eq {α β : Type*} [BEq α] [LawfulBEq α] [BEq β] [LawfulBEq β] {f : α → β} (I : Injective f) {a b : α} : (f a == f b) = (a == b) := by");
    assert_parses("theorem two_mul_count_bool_eq_ite (hl : IsChain (· ≠ ·) l) (b : Bool) : 2 * count b l = if Even (length l) then length l else if Option.some b == l.head? then length l + 1 else length l - 1 := by");
}

#[test]
fn open_scoped_in_term() {
    assert_parses("theorem trStmts₁_run {k : K} {s : StAct K Γ σ k} {q : TM2.Stmt Γ Λ σ} : open scoped Classical in trStmts₁ (stRun s q) = {go k s q, ret q} ∪ trStmts₁ q := by");
    assert_parses("lemma coe_dpow_eq (n : ℕ) (x : ℤ_[p]) : ((dividedPowers p).dpow n x : ℚ_[p]) = open scoped Classical in if _ : x ∈ Ideal.span {(p : ℤ_[p])} then inverse (n ! : ℚ_[p]) * x ^ n else 0 := by");
}

#[test]
fn list_literal_of_lists() {
    assert_parses("theorem sublists'_singleton (a : α) : sublists' [a] = [[], [a]] := rfl");
    assert_parses("theorem permutations'Aux_eq_permutationsAux2 (t : α) (ts : List α) : permutations'Aux t ts = (permutationsAux2 t [] [ts ++ [t]] ts id).2 := by");
    assert_parses("theorem sublists_singleton (a : α) : sublists [a] = [[], [a]] := rfl");
}

#[test]
fn return_in_term_position() {
    assert_parses("theorem ret_eq_some (a : α) : (return a : Part α) = some a := rfl");
    assert_parses("theorem pure_def (a) : (return a : Computation α) = pure a := rfl");
}

#[test]
fn keyword_as_name() {
    assert_parses("theorem structure_simpleGraphOfStructure [S : Language.graph.Structure V] [V ⊨ Theory.simpleGraph] : (simpleGraphOfStructure V).structure = S := by");
    assert_parses("def «end» {a : V} : ∀ {b : V}, Path a b → V := sorry");
}

#[test]
fn exists_with_several_untyped_binders() {
    assert_parses("theorem TotalSpace.exists {p : TotalSpace F E → Prop} : (∃ x, p x) ↔ ∃ b y, p ⟨b, y⟩ := ⟨fun ⟨x, hx⟩ ↦ ⟨x.proj, x.snd, hx⟩, fun ⟨b, y, h⟩ ↦ ⟨⟨b, y⟩, h⟩⟩");
}

#[test]
fn bare_typed_lambda_inside_binder_type() {
    assert_parses("theorem isBoundedLinearMap_continuousMultilinearMap_comp_linear (g : G →L[𝕜] E) : IsBoundedLinearMap 𝕜 fun f : ContinuousMultilinearMap 𝕜 (fun _ : ι => E) F => f.compContinuousLinearMap fun _ => g := (ContinuousMultilinearMap.compContinuousLinearMapL (ι := ι) (F := F) (fun _ ↦ g))");
}

#[test]
fn nested_tuple_pattern_lambda() {
    assert_parses("theorem run_pass (cmd : WriterT ω M (α × (ω → ω))) : WriterT.run (MonadWriter.pass cmd) = (fun ((a, f), w) ↦ (a, f w)) <$> cmd.run := rfl");
    assert_parses("theorem image_sumElim_product_antidiagonal {β : Type*} [DecidableEq β] {x : α →₀ ℕ} {y : β →₀ ℕ} : image (fun ((x, y), z, w) ↦ (x.sumElim z, y.sumElim w)) (antidiagonal x ×ˢ antidiagonal y) = antidiagonal (x.sumElim y) := by");
}
