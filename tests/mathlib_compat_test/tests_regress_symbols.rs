//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! New operator symbols and notations (e.g. `↧`, `⋔`, `+-+`, `∗`, `^^`, `!₂[..]`).
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and checks that the normalized text parses
//! to the end of the input and keeps the operands of the rewritten notation.

use super::corpus::{assert_lex_error_normalizes, assert_normalizes};

#[test]
fn carrier_lift_prefix() {
    assert_normalizes(
        "def lift (s : Fan f) : s.pt ⟶ ↧(∀ j, f j) := ofHom",
        &["(CatOf (∀ j, f j))"],
        &["↧"],
    );
    assert_normalizes(
        "def pointOfClosedPoint : Spec ↧K ⟶ X := Spec.map (residueFieldIsoBase f x hx).hom ≫ X.fromSpecResidueField x",
        &["(CatOf K)"],
        &["↧"],
    );
    assert_normalizes(
        "def kernelIsoKer {G H : AddCommGrpCat.{u}} (f : G ⟶ H) : kernel f ≅ ↧f.hom.ker where hom := ofHom",
        &["Congr  (CatOf ("],
        &["↧"],
    );
    assert_normalizes(
        "theorem comul_tensorObj : Coalgebra.comul (R := R) (A := (↧M ⊗ ↧N : CoalgCat R)) = Coalgebra.comul (A := M ⊗[R] N) := by",
        &["(CatOf M)", "(CatOf N)"],
        &[],
    );
    assert_normalizes(
        "theorem int_hom_ext {G : AddCommGrpCat.{0}} (f g : ↧ℤ ⟶ G) (w : f (1 : ℤ) = g (1 : ℤ)) : f = g := hom_ext (AddMonoidHom.ext_int w)",
        &["(CatOf Int)"],
        &["↧"],
    );
}

#[test]
fn pullback_hom_infix() {
    assert_normalizes(
        "lemma hasLiftingProperty_iff [HasPushouts C] [HasPullbacks C] [MonoidalCategory C] [MonoidalClosed C] {X Y Z : Arrow C} : HasLiftingProperty (X □ Y).hom Z.hom ↔ HasLiftingProperty Y.hom ((.op X) ⋔ Z).hom := ParametrizedAdjunction.hasLiftingProperty_i",
        &["(X  BoxProd  Y)", "PullbackHom  Z"],
        &["□", "⋔"],
    );
}

#[test]
fn double_caret_infix() {
    assert_normalizes(
        "theorem Bool.add_eq_xor (b c : Bool) : b + c = (b ^^ c) := rfl",
        &["(b  HatHat  c)"],
        &["^^"],
    );
    assert_normalizes(
        "lemma schwartz_zippel_sum_degreeOf {n} {p : MvPolynomial (Fin n) R} (hp : p ≠ 0) (S : Fin n → Finset R) : #{x ∈ S ^^ n | eval x p = 0} / ∏ i, (#(S i) : ℚ≥0) ≤ ∑ i, (p.degreeOf i / #(S i) : ℚ≥0) := by",
        &["(SetOf (fun x -> x Mem S  HatHat  n && eval x p = 0))"],
        &[],
    );
}

#[test]
fn vector_append_infix() {
    assert_normalizes(
        "theorem append_cons (a : α) (v : Vector3 α m) (w : Vector3 α n) : (a :: v) +-+ w = a :: v +-+ w := rfl",
        &["(a  Cons  v)  VAppend  w = a  Cons  v  VAppend  w"],
        &["+-+"],
    );
}

#[test]
fn kleene_star_postfix_after_closing_bracket() {
    assert_normalizes(
        "theorem kstar_idem (a : α) : a∗∗ = a∗ := kstar_eq_self.2 ⟨kstar_mul_kstar _, one_le_kstar⟩",
        &["a_Star_Star = a_Star"],
        &["∗"],
    );
    // W6: `separate_glued_arguments` puts a space before an application argument glued to
    // the term before it (`(singleton b)_Star` → `(singleton b) _Star`); Lean's application needs whitespace before each argument.
    // Same reading as before (the head applied to the postfix word `_Star`, which binds tighter than `*` as before), every operand kept.
    assert_normalizes(
        "theorem pumping_lemma [Fintype σ] {x : List α} (hx : x ∈ M.accepts) : ∃ a b c, x = a ++ b ++ c ∧ b ≠ [] ∧ {a} * {b}∗ * {c} ≤ M.accepts := by",
        &["(singleton a) * (singleton b) _Star * (singleton c)"],
        &[],
    );
}

#[test]
fn euclidean_vector_literal() {
    assert_normalizes(
        "lemma dist_eq_one_iff {x₀ y₀ x₁ y₁ : ℝ} : dist !₂[x₀, y₀] !₂[x₁, y₁] = 1 ↔ (x₀ - x₁) ^ 2 + (y₀ - y₁) ^ 2 = 1 := by",
        &["EuclideanVec [x0, y0] EuclideanVec [x1, y1]"],
        &["!₂"],
    );
}

#[test]
fn restricted_product_binder() {
    assert_normalizes(
        "lemma exists_inclusion_eq_of_eventually (h : 𝓕 ≤ 𝓖) {x : Πʳ i, [R i, A i]_[𝓕]} (hx𝓖 : ∀ᶠ i in 𝓖, x i ∈ A i) : ∃ x' : Πʳ i, [R i, A i]_[𝓖], inclusion R A h x' = x := ⟨⟨x.val, hx𝓖⟩, rfl⟩",
        &["(RestrictedProduct (fun i -> R i) (fun i -> A i) FourierF)", "(RestrictedProduct (fun i -> R i) (fun i -> A i) 𝓖)"],
        &[],
    );
}

#[test]
fn type_vec_append_triple_colon() {
    assert_normalizes(
        "theorem appendFun_inj {α α' : TypeVec n} {β β' : Type*} {f f' : α ⟹ α'} {g g' : β → β'} : (f ::: g : (α ::: β) ⟹ _) = (f' ::: g' : (α ::: β) ⟹ _) → f = f' ∧ g = g' := sorry",
        &["(f  AppendTypeVec  g : (α  AppendTypeVec  β)  LongImpl  _)"],
        &["⟹"],
    );
    assert_normalizes(
        "theorem repeat_eq_append1 {β} {n} (α : TypeVec n) : repeatEq (α ::: β) = splitFun (α := (α ⊗ α) ::: _) (α' := («repeat» n Prop) ::: _) (repeatEq α) (uncurry Eq) := sorry",
        &["repeatEq (α  AppendTypeVec  β)", "(α  TensorProd  α)  AppendTypeVec  _"],
        &[":::"],
    );
}

#[test]
fn symmetric_tensor_power_big_operator() {
    assert_normalizes(
        "lemma tprod_equiv (e : Perm ι) (f : ι → M) : (⨂ₛ[R] i, f (e i)) = ⨂ₛ[R] i, f i := sorry",
        &["(SymmetricPower.tprod (R) (fun i -> f (e i)))"],
        &["⨂", "ₛ"],
    );
}

/// `^^^` is `HXor.hXor`, not `^^` followed by `^`.
#[test]
fn triple_caret_is_xor() {
    assert_normalizes(
        "theorem xor_comm (a b : Fin k) : a ^^^ b = b ^^^ a := sorry",
        &["a  Xor  b = b  Xor  a"],
        &["HatHat", "^"],
    );
}

/// The actions through the opposite type, `a +ᵥ> b`, `b <+ᵥ a`, `a •> b`, `b <• a`
/// (Algebra/Group/Action/Opposite.lean), each keep both operands.
#[test]
fn opposite_actions() {
    assert_normalizes(
        "example : a₁ +ᵥ> b <+ᵥ a₂ = (a₁ +ᵥ> b) <+ᵥ a₂ := sorry",
        &["a1  LeftVAdd  b  RightVAdd  a2 = (a1  LeftVAdd  b)  RightVAdd  a2"],
        &["ᵥ", ">", "<"],
    );
    assert_normalizes(
        "example : b <• a = MulOpposite.op a • b := sorry",
        &["b  RightSMul  a = (MulOpposite.op) a  SMul  b"],
        &["•", "<"],
    );
    assert_normalizes(
        "example : a₁ •> a₂ •> b = a₁ •> (a₂ •> b) := sorry",
        &["a1  LeftSMul  a2  LeftSMul  b = a1  LeftSMul  (a2  LeftSMul  b)"],
        &["•"],
    );
}

/// `+ᵥ` and `-ᵥ` (torsor actions) are infix words between their operands.
#[test]
fn torsor_vadd_and_vsub() {
    assert_normalizes(
        "theorem dist_eq_norm_vsub (x y : P) : dist x y = ‖x -ᵥ y‖ := sorry",
        &["dist x y = (Norm (x  VSub  y))"],
        &["ᵥ"],
    );
    // W6: the normalizer turns the `↑` of Mathlib's `↑ₐ` (`algebraMap`) into `coe` and leaves
    // `ₐ` after a space. The lexer before W6 read `ₐ` as an identifier; Lean's tokenizer: `ₐ` is a subscript letter (`isSubScriptAlnum`), it may continue an identifier
    // (`isIdRest`) but not start one (`isIdFirst`), and no token starts with it.
    // The `+ᵥ` rewrite under test is still checked on the normalized text.
    assert_lex_error_normalizes(
        "theorem vadd_eq (a : A) (r : R) : r +ᵥ σ a = σ (↑ₐ r + a) := sorry",
        'ₐ',
        &["r  VAdd  σ a = σ ("],
        &["+ᵥ"],
    );
}

/// `Πʳ i, [R i, A i]` without `_[𝓕]` is restricted along `cofinite`; a filter of
/// several tokens stays one argument.
#[test]
fn restricted_product_default_and_compound_filter() {
    assert_normalizes(
        "def mulSingle (x : G i) : Πʳ i, [G i, A i] := sorry",
        &["(RestrictedProduct (fun i -> G i) (fun i -> A i) cofinite)"],
        &["Πʳ"],
    );
    assert_normalizes(
        "theorem isEmbedding_coe_of_principal : IsEmbedding ((↑) : Πʳ i, [R i, A i]_[𝓟 S] → Π i, R i) := sorry",
        &["(RestrictedProduct (fun i -> R i) (fun i -> A i) ( Principal  S))"],
        &["Πʳ", "_["],
    );
    assert_normalizes(
        "def coeUnits : Πʳ i, [R i, B i]_[𝓕]ˣ →* (i : ι) → (R i)ˣ := sorry",
        &[
            "(Units (RestrictedProduct (fun i -> R i) (fun i -> B i) FourierF))",
            "(Units (R i))",
        ],
        &["ˣ", "cofinite"],
    );
}

/// A typed binder, `Πʳ (i : ι), …` or `Πʳ i : ι, …`, stays the binder of both functions.
#[test]
fn restricted_product_typed_binder() {
    assert_normalizes(
        "lemma continuous_rng_of_principal_iff_forall {X : Type*} [TopologicalSpace X] {f : X → Πʳ (i : ι), [R i, A i]_[𝓟 S]} : Continuous f ↔ ∀ i : ι, Continuous ((fun x ↦ x i) ∘ f) := sorry",
        &["(RestrictedProduct (fun (i : ι) -> R i) (fun (i : ι) -> A i) ( Principal  S))"],
        &["Πʳ", "ʳ"],
    );
    assert_normalizes(
        "def mulSingleMonoidHom [∀ i, Monoid (G i)] [∀ i, SubmonoidClass (S i) (G i)] (i : ι) : (G i) →* Πʳ (i : ι), [G i, A i] := sorry",
        &["(RestrictedProduct (fun (i : ι) -> G i) (fun (i : ι) -> A i) cofinite)"],
        &["ʳ"],
    );
    assert_normalizes(
        "theorem continuous_dom_pi {n : Type*} [Finite n] {X : Type*} [TopologicalSpace X] {A : n → ι → Type*} [∀ j i, TopologicalSpace (A j i)] {C : (j : n) → (i : ι) → Set (A j i)} (hCopen : ∀ j i, IsOpen (C j i)) {f : (Π j : n, Πʳ i : ι, [A j i, C j i]) → X} : Continuous f ↔ ∀ (S : Set ι) (hS : cofinite ≤ 𝓟 S), Continuous (f ∘ Pi.map fun _ ↦ inclusion _ _ hS) := sorry",
        &["(RestrictedProduct (fun (i : ι) -> A j i) (fun (i : ι) -> C j i) cofinite)"],
        &["ʳ"],
    );
}
