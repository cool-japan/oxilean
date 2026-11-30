//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! Declarations that keep their body: `structure`, `class` (with
//! `class inductive` and `class abbrev`), `inductive` and `alias`, plus the
//! `abbrev` heads without a type whose binders become `fun` binders.
//!
//! Each test holds real Mathlib4 declarations and checks that the
//! normalized text parses to the end of the input.

use super::corpus::assert_parses;

#[test]
fn alias_single_name() {
    assert_parses("alias AlgEquivClass.commutes := AlgHomClass.commutes");
    assert_parses("alias toAlgEquiv := AlgEquiv.ofClass");
    assert_parses("alias coe_coe := AlgEquiv.coe_ofClass");
}

#[test]
fn alias_iff_directions() {
    assert_parses("alias ⟨not_isUnit_of_zero_mem, zero_mem⟩ := spectrum.zero_mem_iff");
    assert_parses("alias ⟨isUnit_of_zero_notMem, zero_notMem⟩ := spectrum.zero_notMem_iff");
    assert_parses("alias ⟨of_algebraMap_mem, algebraMap_mem⟩ := spectrum.algebraMap_mem_iff");
}

#[test]
fn structure_params_with_instance_binders() {
    assert_parses("structure AddConstMap (G H : Type*) [Add G] [Add H] (a : G) (b : H) where (toFun : G → H) (map_add_const' (x : G) : toFun (x + a) = toFun x + b)");
}

#[test]
fn structure_extends_terms() {
    assert_parses("structure AddConstEquiv (G H : Type*) [Add G] [Add H] (a : G) (b : H) extends G ≃ H, G →+c[a, b] H");
}

#[test]
fn structure_extends_with_projection_name() {
    assert_parses("structure IsSpanningSubgraph (H G : Graph α β) : Prop extends le : H ≤ G where (vertexSet_eq : V(H) = V(G))");
    assert_parses("structure IsClosedSubgraph (H G : Graph α β) : Prop extends isInducedSubgraph : IsInducedSubgraph H G where (closed : ∀ ⦃e x⦄, G.Inc e x → x ∈ V(H) → e ∈ E(H))");
}

#[test]
fn structure_explicit_constructor() {
    assert_parses(
        "structure BoolRing where of :: (carrier : Type u) [booleanRing : BooleanRing carrier]",
    );
    assert_parses("structure Hom (A B : CommHopfAlgCat.{v} R) where mk :: (hom' : A →ₐc[R] B)");
}

#[test]
fn structure_universe_names() {
    assert_parses("structure PointedMap.{u, v} (Γ : Type u) (Γ' : Type v) [Inhabited Γ] [Inhabited Γ'] : Type max u v where (f : Γ → Γ') (map_pt' : f default = default)");
    assert_parses("structure Part.{u} (α : Type u) : Type u where (Dom : Prop) (get : Dom → α)");
}

#[test]
fn structure_field_name_groups() {
    assert_parses("structure Box (ι : Type*) where (lower upper : ι → ℝ) (lower_lt_upper : ∀ i, lower i < upper i)");
    assert_parses("structure TransvectionStruct where (i j : n) (hij : i ≠ j) (c : R)");
}

#[test]
fn structure_deriving_clause() {
    assert_parses("structure GenContFract.Pair where (a : α) (b : α) deriving Inhabited");
    assert_parses("structure QuadraticAlgebra (R : Type u) (a b : R) : Type u where (re : R) (im : R) deriving DecidableEq");
}

#[test]
fn structure_field_binder_with_default_value() {
    assert_parses("structure IsComplex : Prop where (zero (i : ℕ) (hi : i + 2 ≤ n := by omega) : S.map' i (i + 1) ≫ S.map' (i + 1) (i + 2) = 0)");
}

#[test]
fn class_params_and_out_params() {
    assert_parses("class AddConstMapClass (F : Type*) (G H : outParam Type*) [Add G] [Add H] (a : outParam G) (b : outParam H) [FunLike F G H] : Prop where (map_add_const (f : F) (x : G) : f (x + a) = f x + b)");
}

#[test]
fn class_field_default_override() {
    assert_parses("class SeminormedAddGroup (E : Type*) extends Norm E, AddGroup E, PseudoMetricSpace E where (dist := sorry) (dist_eq : ∀ x y, dist x y = ‖-x + y‖ := sorry)");
    assert_parses("class NormedAddGroup (E : Type*) extends Norm E, AddGroup E, MetricSpace E where (dist := sorry) (dist_eq : ∀ x y, dist x y = ‖-x + y‖ := sorry)");
}

#[test]
fn class_field_with_let_in_its_type() {
    // The `:=` of `letI I := …` is not the default value of the field.
    assert_parses("class HasSplitMultiplicativeReduction (W : WeierstrassCurve K) : Prop extends W.HasMultiplicativeReduction R where (splitMultiplicativeReduction : letI I := W.integralModel R; Splits <| .map (algebraMap R (ResidueField R)) <| C I.c₄ * X ^ 2 + C (I.a₁ * I.c₄) * X - C (54 * I.b₆ - 3 * I.b₂ * I.b₄ + I.a₂ * I.c₄))");
}

#[test]
fn class_instance_field() {
    assert_parses("class IsRegular extends P.IsProper where [wf : WellFounded P.AncestralRel]");
    assert_parses(
        "class IsFiltered : Prop extends IsFilteredOrEmpty C where [nonempty : Nonempty C]",
    );
}

#[test]
fn class_field_with_strict_implicit_binder() {
    assert_parses("class Module.IsTorsionFree where (isSMulRegular ⦃r : R⦄ : IsRegular r → IsSMulRegular M r)");
    assert_parses("class GradeMinOrder (𝕆 α : Type*) [Preorder 𝕆] [Preorder α] extends GradeOrder 𝕆 α where (isMin_grade ⦃a : α⦄ : IsMin a → IsMin (grade a))");
}

#[test]
fn class_inductive() {
    assert_parses("class inductive ExpChar : ℕ → Prop | zero [CharZero R] : ExpChar 1 | prime {q : ℕ} (hprime : q.Prime) [hchar : CharP R q] : ExpChar q");
    assert_parses("class inductive IsGCDMonoid (α : Type*) [CommMonoidWithZero α] : Prop | intro : GCDMonoid α → IsGCDMonoid α");
    assert_parses("class inductive IsCharThreeNF : Prop | of_j_ne_zero [W.IsCharThreeJNeZeroNF] : IsCharThreeNF | of_j_eq_zero [W.IsShortNF] : IsCharThreeNF");
}

#[test]
fn class_abbrev() {
    assert_parses("class abbrev IsAffineAddMonoid (M : Type*) [AddCommMonoid M] : Prop := IsCancelAdd M, AddMonoid.FG M, HasUniqueDiv M");
    assert_parses("class abbrev IsAffineMonoid (M : Type*) [CommMonoid M] : Prop := IsCancelMul M, Monoid.FG M, HasUniqueRoots M");
    assert_parses("class abbrev CommGrpObj := GrpObj X, IsCommMonObj X");
}

#[test]
fn inductive_without_result_type() {
    assert_parses("inductive FinsetResult where | finset (s : Term) | univ | Iio (n : Term) | Iic (n : Term) | Ioi (n : Term) | Ici (n : Term)");
    assert_parses("inductive StackEntry where | star | expr (info : ExprInfo)");
    assert_parses("inductive AbelMode where | term | raw");
}

#[test]
fn inductive_constructor_binders_and_deriving() {
    assert_parses("inductive Premise where | const (declName : Name) | fvar (fvarId : FVarId) deriving Inhabited");
    assert_parses(
        "inductive Point | zero | some (x y : R) (h : W'.Nonsingular x y) deriving DecidableEq",
    );
}

#[test]
fn inductive_constructors_named_by_keywords() {
    assert_parses("inductive Key where | star | labelledStar (id : Nat) | opaque | const (declName : Name) (nargs : Nat) | fvar (fvarId : FVarId) (nargs : Nat) | bvar (deBruijnIndex nargs : Nat) | lit (v : Literal) | sort | lam | forall | proj (typeName : Name) (idx nargs : Nat) deriving Inhabited, BEq");
}

#[test]
fn abbrev_untyped_head_binders_become_lambda_binders() {
    assert_parses("abbrev Writer ω := sorry");
    assert_parses("abbrev FunLike F α β := sorry");
    assert_parses("abbrev TreeM α := sorry");
}

#[test]
fn implicit_binder_right_after_the_name() {
    // `{P}` right after the name is a Lean 4 implicit binder, not a
    // universe list (see `normalize_heads::header`).
    assert_parses("structure IsIdeal {P} [LE P] (I : Set P) : Prop where (IsLowerSet : IsLowerSet I) (Nonempty : I.Nonempty) (Directed : DirectedOn (· ≤ ·) I)");
    assert_parses("class CSLiftVal {α} {β : outParam (Type u)} [CSLift α β] (a : α) (b : outParam β) : Prop where (eq : b = CSLift.lift a)");
}
