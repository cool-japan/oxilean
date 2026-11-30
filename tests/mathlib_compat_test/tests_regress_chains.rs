//! Regression tests for the projection chains, named arguments and
//! declaration heads of Mathlib4 statements.
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and checks with `assert_normalizes` that the
//! normalized text still holds every operand of the statement.

#[allow(unused_imports)]
use super::corpus::{assert_normalizes, assert_parses, parse_outcome};
use super::tests_tools::env_path;

/// Parse each line of the file named by `MATHLIB_COMPAT_RAW` as it is,
/// without the normalizer, and print the outcome: shows which surface forms
/// the parser accepts before a pass is written to emit them.
#[test]
#[ignore]
fn raw_parse_probe() {
    let Some(path) = env_path("MATHLIB_COMPAT_RAW") else {
        println!("[SKIP] set MATHLIB_COMPAT_RAW to a file with one OxiLean declaration per line");
        return;
    };
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with("--") {
            continue;
        }
        println!("{:?}\n  raw: {line}", parse_outcome(line));
    }
}

#[test]
fn projection_chain_keeps_every_field() {
    assert_normalizes(
        "lemma partialProd_contractNth {G : Type*} [Monoid G] {n : ℕ} (g : Fin (n + 1) → G) (a : Fin (n + 1)) : partialProd (contractNth a (· * ·) g) = partialProd g ∘ a.succ.succAbove := sorry",
        &["(a.succ.succAbove)"],
        &["((a.succ))"],
    );
    assert_normalizes(
        "theorem range_comp (f : A →ₐ[R] B) (g : B →ₐ[R] C) : (g.comp f).range = f.range.map g := sorry",
        &["(f.range.map) g", "(range (g.comp f))"],
        &["((f.range))"],
    );
    assert_normalizes(
        "lemma mem_unitsFstOne {x : (Unitization R A)ˣ} : x ∈ unitsFstOne R A ↔ x.val.fst = 1 := sorry",
        &["(x.val.fst) = 1"],
        &[],
    );
    assert_normalizes(
        "instance : K.flip.flip.HasTotal c := sorry",
        &["(K.flip.flip.HasTotal) c"],
        &[],
    );
}

#[test]
fn projection_chain_ending_in_capitalized_name() {
    assert_normalizes(
        "theorem colimitInvAux_eq_of_rel (x y : Σ j, F.obj j) (h : Types.FilteredColimit.Rel (F ⋙ forget GrpCat) x y) : colimitInvAux.{v, u} F x = colimitInvAux F y := sorry",
        &["(Types.FilteredColimit.Rel) (F  CompFunctor  forget GrpCat) x y"],
        &["((Types.FilteredColimit))"],
    );
}

#[test]
fn keyword_field_rename_stays_on_word_boundaries() {
    assert_normalizes(
        "lemma ι_fromFreeYonedaCoproduct_apply (m : M.Elements) (X : Cᵒᵖ) (x : m.freeYoneda.obj X) : M.fromFreeYonedaCoproduct.app X ((M.ιFreeYonedaCoproduct m).app X x) = m.fromFreeYoneda.app X x := sorry",
        &["M.fromFreeYonedaCoproduct.app", "m.fromFreeYoneda.app"],
        &["from_"],
    );
}

#[test]
fn anonymous_constructor_after_term_keeps_its_name() {
    assert_normalizes(
        "theorem Walk.setOfPred_length_eq_zero (u : V) : {p : G.Walk u u | p.length = 0} = {.nil} := sorry",
        &["(singleton nil)"],
        &["(singleton )"],
    );
}

#[test]
fn named_arguments_keep_their_name() {
    assert_normalizes(
        "theorem _root_.NonUnitalSubalgebra.toSubmodule_toNonUnitalSubalgebra (S : NonUnitalSubalgebra R A) : (S.toSubmodule.toNonUnitalSubalgebra fun _ _ => mul_mem (s := S)) = S := sorry",
        &["mul_mem (s := S)"],
        &["mul_mem (S)"],
    );
    assert_normalizes(
        "theorem conjNeg_symm : (conjNeg (a := a) (b := b)).symm = conjNeg := sorry",
        &["(symm (conjNeg (a := a) (b := b)))"],
        &[],
    );
    assert_normalizes(
        "lemma centerCongr_refl : centerCongr (.refl (R := R) (A₁ := A)) = .refl := sorry",
        &["(refl (R := R) (A1 := A))"],
        &[],
    );
    assert_normalizes(
        "instance (priority := low) IsNoetherianRing.isClosed_ideal {R : Type*} [CommRing R] [TopologicalSpace R] [IsTopologicalRing R] [IsNoetherianRing R] [CompactSpace R] [T2Space R] (I : Ideal R) : IsClosed (X := R) I := sorry",
        &["IsClosed (X := R) I", "(priority := low)"],
        &[],
    );
}

#[test]
fn binder_default_values_are_kept() {
    // The binder and its default value stay. How the head writes them depends on the head pass
    // (`(ι : optParam (Type) (PUnit))` in a statement, `(ι : Type := PUnit)` where the head
    // binders are kept as written), so only the binder and the value are asserted.
    assert_normalizes(
        "def id (M : Type v) (ι : Type* := PUnit) [AddCommMonoid M] [Unique ι] : (⨁ _ : ι, M) ≃+ M := sorry",
        &["(ι : ", "PUnit)"],
        &[],
    );
    assert_normalizes(
        "theorem _root_.IsUnit.isStrictlyPositive_iff_conjugate_of_isSelfAdjoint (a b : A) (hb : IsUnit b) (hb₂ : IsSelfAdjoint b := by cfc_tac) : IsStrictlyPositive (b * a * b) ↔ IsStrictlyPositive a := sorry",
        &["(hb2 : ", "IsSelfAdjoint b"],
        &[],
    );
}

#[test]
fn untyped_definition_keeps_its_binders() {
    // Whether the binders stay in the head (`def p (k : Nat) := sorry`) or become a
    // `forall` over an omitted type (`def p : forall (k : Nat), _ := sorry`) depends on the
    // head pass; the binders are asserted, and that nothing replaces them.
    assert_normalizes(
        "def p (k : ℕ) := sorry",
        &["(k : Nat)"],
        &["def p := sorry"],
    );
    assert_normalizes(
        "def Hom.Simps.hom (A B : AlgCat.{v} R) (f : Hom A B) := sorry",
        &["(A B : AlgCat R) (f : Hom A B)"],
        &[],
    );
}

#[test]
fn tactic_block_type_keeps_its_statement() {
    assert_normalizes(
        "theorem algEquiv_symm_apply (e : α ≃ β) [Semiring β] [Algebra R β] (b : β) : by letI := Equiv.semiring e; letI := Equiv.algebra R e; exact (algEquiv R e).symm b = e.symm b := sorry",
        &["(Equiv.semiring) e", "(Equiv.algebra) R e", "(symm (algEquiv R e)) b = (e.symm) b"],
        &["(b : β), _ :="],
    );
    assert_normalizes(
        "lemma comp.isScalarTower [SMul M β] [SMul α β] [IsScalarTower M α β] (g : N → M) : by haveI := comp α g; haveI := comp β g; exact IsScalarTower N α β := sorry",
        &["comp α g", "comp β g", "IsScalarTower N α β"],
        &[],
    );
}

#[test]
fn boolean_if_becomes_cond() {
    assert_normalizes(
        "theorem cond {c : α → Bool} {f : α → σ} {g : α → σ} (hc : Primrec c) (hf : Primrec f) (hg : Primrec g) : Primrec fun a => bif (c a) then (f a) else (g a) := sorry",
        &["(cond (c a) (f a) (g a))"],
        &["sorry :="],
    );
    assert_normalizes(
        "lemma Lattice.BicartSq.multicoequalizerDiagram {T : Type u} [CompleteLattice T] {x₁ x₂ x₃ x₄} (sq : BicartSq x₁ x₂ x₃ x₄) : CompleteLattice.MulticoequalizerDiagram (T := T) x₄ (fun i ↦ bif i then x₃ else x₂) (fun i j ↦ bif i then bif j then x₃ else x₁ else bif j then x₁ else x₂) := sorry",
        &["(cond i x3 x2)", "(cond j x3 x1)", "(cond j x1 x2)"],
        &["bif"],
    );
}

#[test]
fn if_then_else_ascription_types_the_whole_conditional() {
    assert_normalizes(
        "lemma ite_zero_smul (a : M₀) (b : A) : (if p then a else 0 : M₀) • b = if p then a • b else 0 := sorry",
        &["((ite p a 0) : M0)  SMul  b"],
        &["(0 : M0)"],
    );
}

#[test]
fn if_then_else_branch_with_prefix_operator_is_parenthesized() {
    assert_normalizes(
        "lemma neg_one_zpow_eq_ite : (-1 : α) ^ n = if Even n then 1 else -1 := sorry",
        &["(ite (Even n) 1 (-1))"],
        &[],
    );
}

#[test]
fn empty_ascription_without_space() {
    assert_normalizes(
        "instance : IsIso (𝟙 X:).r := sorry",
        &["(r ( CatId  X))"],
        &[":)"],
    );
    assert_normalizes(
        "instance : IsIso (𝟙 X:).l := sorry",
        &["(l ( CatId  X))"],
        &[":)"],
    );
}

#[test]
fn let_bound_function_with_else_ending_at_semicolon() {
    assert_normalizes(
        "example (x y t : Register) : let map v := if v = \"x\" then x else if v = \"y\" then y else 0; let p := Expr.sum (Expr.sum (Expr.var \"x\") (Expr.const 3)) (Expr.sum (Expr.var \"x\") (Expr.sum (Expr.var \"y\") (Expr.const 2))); compile map p t = [load x, sto t, li 3, add t, sto t, load x, sto (t + 1), load y, sto (t + 2), li 2, add (t + 2), add (t + 1), add t] := sorry",
        &["let map := fun v -> (ite (v = \"x\") x (ite (v = \"y\") y 0)) in let p :=", "in compile map p t"],
        &[],
    );
}

#[test]
fn let_statement_keeps_its_body() {
    assert_normalizes(
        "lemma changeOriginSeriesTerm_changeOriginIndexEquiv_symm (n t) : let s := changeOriginIndexEquiv.symm ⟨n, t⟩; p.changeOriginSeriesTerm s.1 s.2.1 s.2.2 s.2.2.property (fun _ ↦ x) (fun _ ↦ y) = p n (t.piecewise (fun _ ↦ x) fun _ ↦ y) := sorry",
        &["let s := (changeOriginIndexEquiv.symm) (n, t) in (p.changeOriginSeriesTerm)", "(t.piecewise (fun _  ->  x) fun _  ->  y)"],
        &[", _ :="],
    );
}

#[test]
fn dependent_if_keeps_its_hypothesis_name() {
    assert_normalizes(
        "theorem finprod_eq_dif {p : Prop} [Decidable p] (f : p → M) : ∏ᶠ i, f i = if h : p then f h else 1 := sorry",
        &["(dite p (fun (h : p) -> f h) (fun (h : Not p) -> 1))"],
        &["(ite p"],
    );
    assert_normalizes(
        "theorem lie_of [DecidableEq ι] {i j : ι} (x : L i) (y : L j) : ⁅of L i x, of L j y⁆ = if hij : i = j then of L i ⁅x, hij.symm.recOn y⁆ else 0 := sorry",
        &["(dite (i = j) (fun (hij : (i = j)) ->", "(fun (hij : Not (i = j)) -> 0)"],
        &[],
    );
}
