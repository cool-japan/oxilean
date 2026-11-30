//! Regression tests for Mathlib4 declarations whose normalized text used to
//! lose a part of the statement.
//!
//! The passes in `normalize.rs` that take binders, bounds and operators
//! apart.
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and names what has to be in the normalized
//! text, and what must not be.

#[allow(unused_imports)]
use super::corpus::{assert_normalizes, assert_parses};
use super::normalize_binders::annotate_untyped_head_binders;

/// `∀ x ∈ s, P` is `∀ (x : _), x  Mem  s -> P` (the bound used to be dropped),
/// also in chains and inside hypotheses.
#[test]
fn forall_membership_bound_is_kept() {
    assert_normalizes(
        "theorem mem_sInf {S : Set (NonUnitalSubalgebra R A)} {x : A} : x ∈ sInf S ↔ ∀ p ∈ S, x ∈ p := sorry",
        &["∀ (p : _), p  Mem  S -> x  Mem  p"],
        &[],
    );
    assert_normalizes(
        "theorem mul_comm_of_commute (h : ∀ m ∈ M, ∀ n ∈ N, Commute m n) : M * N = N * M := sorry",
        &["∀ (m : _), m  Mem  M -> ∀ (n : _), n  Mem  N -> Commute m n"],
        &[],
    );
    assert_normalizes(
        "lemma isSolvable_of_killingForm_apply_lie_eq_zero (h : ∀ x, ∀ y ∈ derivedSeries R L 1, killingForm R L x y = 0) : IsSolvable L := sorry",
        &["y  Mem  derivedSeries R L 1 -> killingForm"],
        &[],
    );
}

/// The other binder predicates of `∀` keep their bound too: `≤ ≠ ⊆`.
#[test]
fn forall_relation_bound_is_kept() {
    assert_normalizes(
        "theorem StrictMonoOn.Iic_id_le [SuccOrder α] [IsSuccArchimedean α] [OrderBot α] {n : α} {φ : α → α} (hφ : StrictMonoOn φ (Set.Iic n)) : ∀ m ≤ n, m ≤ φ m := sorry",
        &["∀ (m : _), m ≤ n -> m ≤ φ m"],
        &[],
    );
    assert_normalizes(
        "theorem isDedekindDomainInv_iff [IsDomain A] : IsDedekindDomainInv A ↔ ∀ I ≠ (⊥ : FractionalIdeal A⁰ K), I * I⁻¹ = 1 := sorry",
        &["∀ (I : _), I != (Bot : "],
        &[],
    );
    assert_normalizes(
        "theorem AnalyticOnNhd.is_constant_or_isOpen (hg : AnalyticOnNhd ℂ g U) (hU : IsPreconnected U) : (∃ w, ∀ z ∈ U, g z = w) ∨ ∀ s ⊆ U, IsOpen s → IsOpen (g '' s) := sorry",
        &["z  Mem  U -> g z = w", "∀ (s : _), s  Subset  U -> IsOpen s"],
        &[],
    );
}

/// `∃ x ∈ s, P` is `Exists (fun (x : _) -> x  Mem  s ∧ P)`; `∃ a ∉ t` and `∃ t ⊇ s`
/// used to become three binders (`fun NotMem`, `fun Superset`).
#[test]
fn exists_bound_is_a_conjunct() {
    assert_normalizes(
        "lemma mem_shadow_iff_insert_mem : t ∈ ∂ 𝒜 ↔ ∃ a ∉ t, insert a t ∈ 𝒜 := sorry",
        &["Exists (fun (a : _) -> a  NotMem  t ∧ insert a t"],
        &["fun NotMem", "fun t ->"],
    );
    assert_normalizes(
        "theorem exists_measurable_superset_ae_eq (h : NullMeasurableSet s μ) : ∃ t ⊇ s, MeasurableSet t ∧ t =ᵐ[μ] s := sorry",
        &["Exists (fun (t : _) -> t  Superset  s ∧ (MeasurableSet t ∧"],
        &["fun Superset"],
    );
    assert_normalizes(
        "lemma exists_mem_sup : (∃ x ∈ s ⊔ t, P x) ↔ (∃ x₁ ∈ s, ∃ x₂ ∈ t, P (x₁ * x₂)) := sorry",
        &[
            "x  Mem  s  Sup  t ∧ P x",
            "x1  Mem  s ∧ Exists (fun (x2 : _) -> x2  Mem  t ∧ P (x1 * x2))",
        ],
        &[],
    );
    // A body that binds looser than `∧` is parenthesized after the bound.
    assert_normalizes(
        "theorem IsGLB.exists_between_self_add (h : IsGLB s a) (hε : 0 < ε) : ∃ b ∈ s, a ≤ b ∧ b < a + ε := sorry",
        &["b  Mem  s ∧ (a ≤ b ∧ b < a + ε)"],
        &[],
    );
}

/// `∃! y ∈ Q, P` is `ExistsUnique (fun (y : _) -> y  Mem  Q ∧ P)`.
#[test]
fn exists_unique_bound_is_a_conjunct() {
    assert_normalizes(
        "lemma existsUnique_of_mem_le (h : P ≤ Q) (hx : x ∈ P) : ∃! y ∈ Q, x ≤ y := sorry",
        &["ExistsUnique (fun (y : _) -> y  Mem  Q ∧ x ≤ y)"],
        &[],
    );
}

/// `⨆ t ∈ s, f t` keeps its range (`ISup s (fun t -> f t)`); a bound of several
/// words is parenthesized. `⨆ j ≤ i, f j` is Lean's `⨆ j, ⨆ (_ : j ≤ i), f j`.
#[test]
fn big_operator_bound_is_kept() {
    assert_normalizes(
        "theorem closure_sUnion (s : Set (Set R)) : closure (⋃₀ s) = ⨆ t ∈ s, closure t := sorry",
        &["ISup s (fun t -> closure t)"],
        &[],
    );
    assert_normalizes(
        "theorem sInf_add {s : Set ℝ≥0∞} : sInf s + a = ⨅ b ∈ s, b + a := sorry",
        &["IInf s (fun b -> b + a)"],
        &[],
    );
    assert_normalizes(
        "theorem condIndep_iSup_directed_limsup [StandardBorelSpace Ω] (hm : m ≤ m0) [IsFiniteMeasure μ] (h_le : ∀ n, s n ≤ m0) (h_indep : iCondIndep m hm s μ) (hf : ∀ t, p t → tᶜ ∈ f) (hns : Directed (· ≤ ·) ns) (hnsp : ∀ a, p (ns a)) : CondIndep m (⨆ a, ⨆ n ∈ ns a, s n) (limsup s f) hm μ := sorry",
        &["ISup (ns a) (fun n -> s n)"],
        &[],
    );
    assert_normalizes(
        "theorem biSup_le_eq_sup : (⨆ j ≤ i, f j) = (⨆ j < i, f j) ⊔ f i := sorry",
        &[
            "ISup (fun j -> ISup (fun (_ : j ≤ i) -> f j))",
            "ISup (fun j -> ISup (fun (_ : j < i) -> f j))",
        ],
        &[],
    );
    assert_normalizes(
        "theorem biUnion_le : (⋃ j ≤ i, s j) = (⋃ j < i, s j) ∪ s i := sorry",
        &["BigUnion (fun j -> BigUnion (fun (_ : j ≤ i) -> s j))"],
        &[],
    );
    assert_normalizes(
        "lemma uniformity_eq_seminorm : 𝓤 (E →SL[σ₁₂] F) = ⨅ r > 0, 𝓟 {f | ‖-f.1 + f.2‖ < r} := sorry",
        &["IInf (fun r -> IInf (fun (_ : r > 0) ->"],
        &[],
    );
}

/// `⨆ (i ∈ s) (j ∈ t i), f` is `⨆ i ∈ s, ⨆ j ∈ t i, f`: both bounds stay (the
/// first one used to be deleted from the lambda binders).
#[test]
fn big_operator_bound_groups_are_kept() {
    assert_normalizes(
        "theorem _root_.biSup_finsetSigma [CompleteLattice β] (s : Finset ι) (t : ∀ i, Finset (α i)) (f : Sigma α → β) : ⨆ ij ∈ s.sigma t, f ij = ⨆ (i ∈ s) (j ∈ t i), f ⟨i, j⟩ := sorry",
        &["ISup s (fun i -> ISup (t i) (fun j ->"],
        &[],
    );
}

/// `∏ p ∈ s with p.Prime, f p` filters its range: the predicate used to be dropped.
#[test]
fn big_operator_with_filter_is_kept() {
    assert_normalizes(
        "lemma prod_filter_prime_geometric_eq_tsum_factoredNumbers {f : ℕ →* F} (hsum : Summable f) (s : Finset ℕ) : ∏ p ∈ s with p.Prime, (1 - f p)⁻¹ = ∑' m : factoredNumbers s, f m := sorry",
        &["BigProd (Finset.filter (fun p -> ", ") s) (fun p ->"],
        &[],
    );
}

/// Bracket groups outside binder chains are terms: both branches of `ite`, a list
/// literal and the index of `[[n]]` used to be deleted as if they were binders.
#[test]
fn bracket_groups_outside_binder_chains_are_kept() {
    assert_normalizes(
        "theorem interior_paramSet : interior (paramSet K) = Set.univ.pi fun w ↦ if w = w₀ then Set.Iio 0 else Set.Ioo 0 1 := sorry",
        &["(ite (w = w0) (Set.Iio 0) (Set.Ioo 0 1))"],
        &[],
    );
    assert_normalizes(
        "theorem destutter'_singleton : [b].destutter' R a = if R a b then [a, b] else [a] := sorry",
        &["(ite (R a b) "],
        &["(ite (R a b)  ("],
    );
    assert_normalizes(
        "theorem ncoeff_of_coeff (f : ℤ → Module.End R V) (hf : ∀ x, BddBelow (Function.support fun y ↦ f y x)) (n : ℤ) : (of_coeff f hf)[[n]] = f (-n - 1) := sorry",
        &["(of_coeff f hf)", "= f (-n - 1)"],
        &["(of_coeff f hf) ="],
    );
}

/// An anonymous instance or hypothesis group inside a binder chain is kept as
/// `(_ : C)` instead of being deleted.
#[test]
fn anonymous_groups_in_binder_chains_are_kept() {
    assert_normalizes(
        "theorem isProperMap_iff_universally_closed {X : Type u} {Y : Type v} [TopologicalSpace X] [TopologicalSpace Y] {f : X → Y} : IsProperMap f ↔ Continuous f ∧ ∀ (Z : Type u) [TopologicalSpace Z], IsClosedMap (Prod.map f id : X × Z → Y × Z) := sorry",
        &["(_ : TopologicalSpace Z), IsClosedMap"],
        &[],
    );
    assert_normalizes(
        "lemma IsIPCOfShape.of_isIso (H : ∀ (J : ι → Type w) [∀ i, SmallCategory (J i)] [∀ i, IsFiltered (J i)] (F : ∀ i, J i ⥤ C) [∀ (i : ι), HasColimit (F i)], ∃ (_ : HasColimit (pointwiseProduct F)), IsIso (colimitPointwiseProductToProductColimit F)) : IsIPCOfShape.{w} ι C := sorry",
        &[
            "(_ : ∀ i, SmallCategory (J i)) (_ : ∀ i, IsFiltered (J i))",
            "(_ : ∀ (i : ι), HasColimit (F i))",
        ],
        &[],
    );
}

/// A comparison in parentheses after `)` is not a lambda binder: `(0 ≤ ·)` used
/// to lose everything after its first operand.
#[test]
fn comparison_after_group_is_kept() {
    assert_normalizes(
        "instance : CanLift Int Nat (fun n : Nat ↦ n) (0 ≤ ·) := sorry",
        &["(0 ≤ "],
        &[],
    );
    assert_normalizes(
        "theorem hasBasis_nhds_of_ne_top (xt : x ≠ ∞) : (𝓝 x).HasBasis (0 < ·) (fun ε => Icc (x - ε) (x + ε)) := sorry",
        &["(0 < "],
        &[],
    );
}

/// A head group closed by a bracket of another kind (`(x⟩`) is left alone
/// instead of being sliced inside a multi-byte character.
#[test]
fn mismatched_head_group_does_not_panic() {
    for decl in [
        "theorem panic1 (x⟩ : x = x := sorry",
        "theorem panic2 ⦃αx) : x = x := sorry",
        "theorem panic3 {x⦄ : x = x := sorry",
    ] {
        assert_eq!(annotate_untyped_head_binders(decl), decl);
    }
}
