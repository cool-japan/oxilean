//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! Declaration head binders: untyped binders, `R[X]`-style notation inside instance brackets, quoted `Q(..)` types.
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and checks that the normalized text parses
//! to the end of the input.

#[allow(unused_imports)]
use super::corpus::assert_parses;
use super::normalize::normalize_lean4_to_oxilean;

/// `]]` closing a bracket notation inside an instance binder (`[DecidableEq F[X]]`)
/// must not be collapsed like the `[[a, b]]` interval notation.
#[test]
fn bracket_notation_inside_instance_binder() {
    assert_parses("theorem separable_gcd_left {F : Type*} [Field F] [DecidableEq F[X]] {f : F[X]} (hf : f.Separable) (g : F[X]) : (EuclideanDomain.gcd f g).Separable := Separable.of_dvd hf (EuclideanDomain.gcd_dvd_left f g)");
    assert_parses("theorem mono_map_natDegree_eq {S F : Type*} [Semiring S] [FunLike F R[X] S[X]] [AddMonoidHomClass F R[X] S[X]] {φ : F} {p : R[X]} (k : ℕ) (fu : ℕ → ℕ) : (φ p).natDegree = fu p.natDegree := by");
    assert_parses("theorem fg_of_finiteType [CommRing R] [Nontrivial R] [h : FiniteType R R[M]] : AddMonoid.FG M := finiteType_iff_fg.1 h");
    assert_parses("lemma _root_.Irreducible.maximalIdeal_eq_closedBall [IsDiscreteValuationRing 𝒪[K]] {ϖ : 𝒪[K]} (h : Irreducible ϖ) : (𝓂[K] : Set 𝒪[K]) = Metric.closedBall 0 ‖ϖ‖ := by");
}

/// Qq quotations `Q(..)` with nested parentheses are matched as a whole and keep
/// the quoted term.
#[test]
fn quoted_qq_types_in_binders() {
    let decl = "def certifyDiagProdList {u : Level} {α : Q(Type u)} (rα : Q(CommRing $α)) (k c : Nat) (rows : Q(List (List $α))) : MetaM ((e : Q($α)) × Q(diagProd $k $c $rows = $e)) := match c with";
    assert_parses(decl);
    let normalized = normalize_lean4_to_oxilean(decl);
    assert!(
        normalized.contains("(rows : (QExpr (List (List α))))"),
        "{normalized}"
    );
    assert_parses("def Sign.mkEqMul (iM : Q(CommGroupWithZero $M)) {a b C d e : Q($M)} {g : Sign M} (pf₁ : Q($a = $(g.expr b))) (pf₂ : Q($b = $C * $d)) (pf₃ : Q($d = $e)) : MetaM Q($a = $C * $(g.expr e)) := do");
    assert_parses("def certifyPermEq {u : Level} {m n : Nat} {α : Q(Type u)} (A : Q(Matrix (Fin $m) (Fin $n) $α)) (Aσ : Q(Matrix (Fin $m) (Fin $n) $α)) (σ : Q(Equiv.Perm (Fin $m))) : Q(($A).submatrix $σ id = $Aσ) := mkExpectedTypeHint");
}

/// A bare untyped binder right before the head colon (`hmul :`, `n :`, `D Q :`) becomes `(x : _)`.
#[test]
fn untyped_binder_before_head_colon() {
    assert_parses("theorem toNonUnitalSubalgebra_mk (p : Submodule R A) hmul : p.toNonUnitalSubalgebra hmul = NonUnitalSubalgebra.mk ⟨⟨⟨p, p.add_mem⟩, p.zero_mem⟩, hmul _ _⟩ p.smul_mem' := rfl");
    assert_parses("lemma geometricMeasure_singleton (hp : p ≠ 0) n : geometricMeasure p {n} = ENNReal.ofReal ((1 - p) ^ n * p) := by");
    assert_parses("def equivProd D Q : D ≀ᵣ Q ≃ (Q → D) × Q where toFun := fun ⟨d, q⟩ => ⟨d, q⟩");
    assert_parses("lemma piCongrLeft_apply_apply {ι ι' : Type*} {X : ι' → Type*} [∀ j, UniformSpace (X j)] (e : ι ≃ ι') (x : ∀ i, X (e i)) i : piCongrLeft e x (e i) = x i := Equiv.piCongrLeft_apply_apply ..");
}

/// A grouped untyped head binder `{N}` / `(p)` stays a binder instead of a singleton set.
#[test]
fn untyped_binder_group_in_head() {
    let decl = "theorem lift_comp_of {N} [Monoid N] (fi : ∀ i, M i →* N) i : (lift fi).comp of = fi i := congr($(lift.symm_apply_apply fi) i)";
    assert_parses(decl);
    let normalized = normalize_lean4_to_oxilean(decl);
    assert!(normalized.contains("forall (N : _)"), "{normalized}");
    let decl = "theorem map_natDegree_eq_natDegree {S F : Type*} [Semiring S] [FunLike F R[X] S[X]] [AddMonoidHomClass F R[X] S[X]] {φ : F} (p) (φ_mon_nat : ∀ n c, c ≠ 0 → (φ (monomial n c)).natDegree = n) : (φ p).natDegree = p.natDegree := by";
    assert_parses(decl);
    let normalized = normalize_lean4_to_oxilean(decl);
    assert!(normalized.contains("(p : _)"), "{normalized}");
}

/// `→ₗ[k[G]]`: the subscript bracket of a linear-map arrow may contain brackets itself.
#[test]
fn arrow_subscript_with_nested_brackets() {
    assert_parses("theorem exists_leftInverse_of_injective (f : V →ₗ[k[G]] W) (hf : LinearMap.ker f = ⊥) : ∃ g : W →ₗ[k[G]] V, g.comp f = .id := by");
}
