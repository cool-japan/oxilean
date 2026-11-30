//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! Big operators and quantifiers whose binder has a type or several groups: `⨁ i : S, …`, `⨁ (i) (j), …`, `∑ x : ∀ i, κ i, …`, `∃ f : ∀ i, s i, …`, `Σ a b, …`.
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and checks that the normalized text parses
//! to the end of the input and keeps the operands of the rewritten notation.

use super::corpus::assert_normalizes;

#[test]
fn binder_type_containing_comma_quantifier() {
    assert_normalizes(
        "theorem bound_of_shell (f : (Π i, E i) →ₘₗ[𝕜] G) {C : ℝ} (hf : ∀ m : ∀ i, E i, (∀ i, ‖m i‖ < ε i) → ‖f m‖ ≤ C * ∏ i, ‖m i‖) (m : ∀ i, E i) : ‖f m‖ ≤ C * ∏ i, ‖m i‖ := bound_of_shell_of_norm_map_coord_zero f",
        &["(∀ i, (Norm (m i)) < ε i)", "(Norm (f m)) ≤ C *  BigProd (fun i -> (Norm (m i)))"],
        &["∏"],
    );
    assert_normalizes(
        "theorem mem_prod_list_ofFn {a : α} {s : Fin n → Set α} : a ∈ (List.ofFn s).prod ↔ ∃ f : ∀ i : Fin n, s i, (List.ofFn fun i ↦ (f i : α)).prod = a := by",
        &["(prod (List.ofFn s))", "Exists (fun (f : (∀ (i : Fin n), s i)) -> (prod (List.ofFn fun i  ->  (f i : α))) = a)"],
        &["∃"],
    );
    assert_normalizes(
        "lemma prod_sum {κ : ι → Type*} [∀ i, Fintype (κ i)] (f : ∀ i, κ i → R) : ∏ i, ∑ j, f i j = ∑ x : ∀ i, κ i, ∏ i, f i (x i) := Finset.prod_univ_sum _ _",
        &["BigProd (fun i -> BigSum (fun j -> f i j", "BigSum (fun (x : (∀ i, κ i)) -> BigProd (fun i -> f i (x i))"],
        &["∑", "∏"],
    );
    assert_normalizes(
        "theorem exists_retraction_of_isClosed {s : Set (∀ n, E n)} (hs : IsClosed s) (hne : s.Nonempty) : ∃ f : (∀ n, E n) → ∀ n, E n, (∀ x ∈ s, f x = x) ∧ range f = s ∧ Continuous f := by",
        &["Exists (fun (f : ((∀ n, E n)  ->  ∀ n, E n)) -> (∀ (x : _), x  Mem  s -> f x = x) ∧ range f = s ∧ Continuous f)"],
        &["∃"],
    );
}

#[test]
fn binder_type_containing_sigma_or_exists() {
    assert_normalizes(
        "def id : ∀ X : Σ i, C i, SigmaHom X X := sorry",
        &["(Sigma (fun i -> C i))"],
        &["Σ"],
    );
    assert_normalizes(
        "def chooseX : ∀ l : List α, ∀ _ : ∃ a, a ∈ l ∧ p a, { a // a ∈ l ∧ p a } := sorry",
        &["(Subtype (fun a -> a  Mem  l ∧ p a))"],
        &["∃", "//"],
    );
}

#[test]
fn binder_predicate_or_fun_binder_type_containing_big_operator() {
    assert_normalizes(
        "theorem finprod_mem_iUnion [Finite ι] {t : ι → Set α} (h : Pairwise (Disjoint on t)) (ht : ∀ i, (t i).Finite) : ∏ᶠ a ∈ ⋃ i : ι, t i, f a = ∏ᶠ i, ∏ᶠ a ∈ t i, f a := by",
        &["BigProd ( BigUnion (fun (i : ι) -> t i)) (fun a -> f a"],
        &["∏ᶠ", "⋃"],
    );
    assert_normalizes(
        "theorem summable_mul_prod_iff_summable_mul_sigma_antidiagonal : (Summable fun x : A × A ↦ f x.1 * g x.2) ↔ Summable fun x : Σ n : A, antidiagonal n ↦ f (x.2 : A × A).1 * g (x.2 : A × A).2 := Finset.HasAntidiagonal.sigmaAntidiagonalEquivProd.summable_iff.symm",
        &["(Summable fun (x : A  Prod  A) ->  f x_fst * g x_snd)", "(x : (Sigma (fun (n : A) -> antidiagonal n)))"],
        &["Σ"],
    );
}

#[test]
fn direct_sum_with_typed_or_grouped_binder() {
    assert_normalizes(
        "def DirectSum.toAddMonoidAlgebra (f : ⨁ _ : ι, M) : AddMonoidAlgebra M ι := .ofCoeff f.toFinsupp",
        &["BigDirectSum (fun (x : ι) -> M)"],
        &["⨁"],
    );
    assert_normalizes(
        "def AddMonoidAlgebra.toDirectSum [Semiring M] (f : AddMonoidAlgebra M ι) : ⨁ _ : ι, M := f.coeff.toDFinsupp",
        &["BigDirectSum (fun (x : ι) -> M)"],
        &["⨁"],
    );
    assert_normalizes(
        "def sigmaLcurryEquiv : (⨁ i : Σ _, _, δ i.1 i.2) ≃ₗ[R] ⨁ (i) (j), δ i j := DFinsupp.sigmaCurryLEquiv",
        &["( BigDirectSum (fun (i : (Sigma (fun _ -> _))) -> δ i_fst i_snd))", "LinearEquiv (R)   BigDirectSum (fun (i) (j) -> δ i j)"],
        &["⨁", "ₗ"],
    );
    assert_normalizes(
        "def sigmaUncurry : (⨁ (i) (j), δ i j) →+ ⨁ i : Σ _i, _, δ i.1 i.2 where toFun := DFinsupp.sigmaUncurry",
        &["( BigDirectSum (fun (i) (j) -> δ i j))", "(Sigma (fun _i -> _))"],
        &["⨁"],
    );
}

#[test]
fn pi_tensor_product_with_ring_argument() {
    assert_normalizes(
        "def map : (⨂[R] i, s i) →ₛₗ[σ₁₂] ⨂[R₂] i, t i := lift <| (tprod R₂).compLinearMap f",
        &[
            "(PiTensorProduct (R) (fun i -> s i))",
            "SemilinearMap (σ12)  PiTensorProduct (R2) (fun i -> t i)",
        ],
        &["⨂", "ₛ"],
    );
    assert_normalizes(
        "def mapIncl (p : Π i, Submodule R (s i)) : (⨂[R] i, p i) →ₗ[R] ⨂[R] i, s i := map fun (i : ι) ↦ (p i).subtype",
        &["(PiTensorProduct (R) (fun i -> p i))", "LinearMap (R)  PiTensorProduct (R) (fun i -> s i)"],
        &["⨂", "ₗ"],
    );
    assert_normalizes(
        "theorem ofDFinsuppEquiv_tprod_apply (x : Π i, Π₀ j, M i j) (p : Π i, κ i) : ofDFinsuppEquiv (tprod R x) p = ⨂ₜ[R] i, x i (p i) := by",
        &["tprod (R) (fun i -> x i (p i))", "DFinsupp (fun j -> M i j)"],
        &["⨂", "ₜ"],
    );
}

#[test]
fn lexicographic_sigma() {
    assert_normalizes(
        "theorem lt_def [LT ι] [∀ i, LT (α i)] {a b : Σₗ i, α i} : a < b ↔ a.1 < b.1 ∨ ∃ h : a.1 = b.1, h.rec a.2 < b.2 := Sigma.lex_iff",
        &["a b : Lex (Sigma (fun i -> α i))", "Exists (fun (h : a_fst = b_fst) -> (h.rec) a_snd < b_snd)"],
        &["Σₗ"],
    );
}

#[test]
fn product_over_prime_factors() {
    assert_normalizes(
        "theorem prodPrimeFactors_apply [CommMonoidWithZero R] {f : ℕ → R} {n : ℕ} (hn : n ≠ 0) : ∏ᵖ p ∣ n, f p = ∏ p ∈ n.primeFactors, f p := ite_eq_right hn",
        &["prodPrimeFactors (fun p -> f p) (n)", "BigProd (n.primeFactors) (fun p -> f p)"],
        &["∏ᵖ"],
    );
    assert_normalizes(
        "theorem prodPrimeFactors_add_of_squarefree [CommSemiring R] {f g : ArithmeticFunction R} (hf : IsMultiplicative f) (hg : IsMultiplicative g) {n : ℕ} (hn : Squarefree n) : ∏ᵖ p ∣ n, (f + g) p = (f * g) n := by",
        &["prodPrimeFactors (fun p -> (f + g) p) (n)", "(f * g) n"],
        &["∏ᵖ"],
    );
}

#[test]
fn sigma_with_several_binder_names() {
    assert_normalizes(
        "theorem mem_iff (S : Subgroupoid C) (F : Σ c d, c ⟶ d) : F ∈ S ↔ F.2.2 ∈ S.arrows F.1 F.2.1 := Iff.rfl",
        &["F : Sigma (fun c -> Sigma (fun d -> c  ->  d", "F_snd_snd  Mem  (S.arrows) F_fst F_snd_fst"],
        &["Σ"],
    );
    assert_normalizes(
        "theorem mem_sInf {s : Set (Subgroupoid C)} {p : Σ c d : C, c ⟶ d} : p ∈ sInf s ↔ ∀ S ∈ s, p ∈ S := mem_sInf_arrows",
        &["p : Sigma (fun (c : C) -> Sigma (fun (d : C) -> c  ->  d"],
        &["Σ"],
    );
    assert_normalizes(
        "def Perm.slice [DecidableEq α] (n m : ℕ) : (Σ' xs ys : List α, xs ~ ys ∧ ys.Nodup) → Σ' xs ys : List α, xs ~ ys ∧ ys.Nodup := sorry",
        &["PSigma (fun (xs : List α) -> PSigma (fun (ys : List α) -> xs Perm ys ∧ (ys.Nodup))"],
        &["Σ"],
    );
}

#[test]
fn sigma_nested_in_binder_type_and_body() {
    assert_normalizes(
        "def sigmaAssoc {α : Type*} {β : α → Type*} (γ : ∀ a : α, β a → Type*) : (Σ ab : Σ a : α, β a, γ ab.1 ab.2) ≃ Σ a : α, Σ b : β a, γ a b where toFun x := ⟨x.1.1, ⟨x.1.2, x.2⟩⟩",
        &["(Sigma (fun (ab : (Sigma (fun (a : α) -> β a))) -> γ ab_fst ab_snd))", "Sigma (fun (a : α) -> Sigma (fun (b : β a) -> γ a b"],
        &["Σ"],
    );
}

#[test]
fn nested_unique_existence() {
    assert_normalizes(
        "theorem ExistsUnique.exists₂ {p : α → Sort*} {q : ∀ (x : α) (_ : p x), Prop} (h : ∃! x, ∃! hx : p x, q x hx) : ∃ (x : _) (hx : p x), q x hx := h.exists.imp fun _ hx ↦ hx.exists",
        &["(h : ExistsUnique (fun x -> ExistsUnique (fun (hx : p x) -> q x hx)))", "Exists (fun (x : _) -> Exists (fun (hx : p x) -> q x hx))"],
        &["∃!"],
    );
}

#[test]
fn big_operator_inside_binder_group_of_big_operator() {
    assert_normalizes(
        "theorem hausdorffMeasure_apply (d : ℝ) (s : Set X) : μH[d] s = ⨆ (r : ℝ≥0∞) (_ : 0 < r), ⨅ (t : ℕ → Set X) (_ : s ⊆ ⋃ n, t n) (_ : ∀ n, ediam (t n) ≤ r), ∑' n, ⨆ _ : (t n).Nonempty, ediam (t n) ^ d := mkMetric_apply _ _",
        &["ISup (fun (r : ENNReal) (_ : 0 < r) -> IInf (fun (t : Nat  ->  Set X) (_ : s  Subset   BigUnion (fun n -> t n)) (_ : ∀ n, ediam (t n) ≤ r) ->", "Tsum (fun n -> ISup (fun (x : (Nonempty (t n))) -> ediam (t n) ^ d))"],
        &["⨆", "⨅", "∑"],
    );
    assert_normalizes(
        "theorem Finite.biSup_iInf_eq {ι : Type v} {κ : ι → Sort w} [Nonempty (∀ a, κ a)] [Order.Coframe α] {s : Set ι} (hs : s.Finite) {f : ∀ a, κ a → α} : ⨆ a ∈ s, ⨅ b, f a b = ⨅ g : ∀ a, κ a, ⨆ a ∈ s, f a (g a) := hs.biInf_iSup_eq (α := αᵒᵈ)",
        &["ISup s (fun a -> IInf (fun b -> f a b", "IInf (fun (g : (∀ a, κ a)) -> ISup s (fun a -> f a (g a)))"],
        &["⨆", "⨅"],
    );
}

#[test]
fn big_operator_over_destructuring_pattern() {
    assert_normalizes(
        "theorem inv_selbergTerms_eq_sum_divisors_moebius_nu {l : ℕ} (hl : Squarefree l) (hnu_nonzero : s.nu l ≠ 0) : (s.selbergTerms l)⁻¹ = ∑ ⟨d, e⟩ ∈ l.divisorsAntidiagonal, (μ d) * (s.nu e)⁻¹ := by",
        &["BigSum (l.divisorsAntidiagonal) (fun (d, e) -> (μ d) * (s.nu e) Inv)"],
        &["∑", "⟨"],
    );
}

#[test]
fn dfinsupp_with_nested_binder_type() {
    assert_normalizes(
        "def dfinsuppFamily (f : Π (p : Π i, κ i), (Π i, M i (p i)) →ₘₛₗ[σ] N p) : (Π i, Π₀ j : κ i, M i j) →ₘₛₗ[σ] Π₀ t : Π i, κ i, N t where toFun x := { toFun := fun p => f p (fun i => x i (p i))",
        &["DFinsupp (fun (j : κ i) -> M i j)", "DFinsupp (fun (t : (forall i, κ i)) -> N t)"],
        &["Π₀"],
    );
}

/// Guard: a filter binder's type ends at `in` (`∀ᶠ x : ∀ i, α i in pi f, …`); this
/// declaration parsed before and must keep parsing with the nested-type rule.
#[test]
fn filter_binder_type_ends_at_in_keyword() {
    assert_normalizes(
        "theorem eventually_pi [Finite ι] (hf : ∀ i, ∀ᶠ x in f i, p i x) : ∀ᶠ x : ∀ i, α i in pi f, ∀ i, p i (x i) := eventually_all.2 fun _i => (hf _).eval_pi",
        &["(hf : ∀ i, FilterEventually (f i) fun (x : _) -> p i x)", "FilterEventually (pi f) fun (x : (∀ i, α i)) -> ∀ i, p i (x i)"],
        &["∀ᶠ"],
    );
}

/// `∑'[L] a, f a` / `∏'[L] a, f a` sum along the summation filter `L`:
/// `tsum (fun a => f a) L`; the body ends at a depth-0 `=` and a body with
/// `if … then … else` keeps both branches.
#[test]
fn infinite_sum_with_summation_filter() {
    assert_normalizes(
        "theorem tsum_op [T2Space α] : ∑'[L] x, op (f x) = op (∑'[L] x, f x) := sorry",
        &["tsum (fun x -> op (f x)) (L)= op (tsum (fun x -> f x) (L))"],
        &["∑", "'["],
    );
    assert_normalizes(
        "theorem tprod_dite_left (P : Prop) [Decidable P] (x : β → P → α) : ∏'[L] b, (if h : P then x b h else 1) = if h : P then ∏'[L] b, x b h else 1 := sorry",
        &[
            "tprod (fun b -> (dite P (fun (h : P) -> x b h) (fun (h : Not P) -> 1))) (L)",
            "(dite P (fun (h : P) -> tprod (fun b -> x b h) (L)) (fun (h : Not P) -> 1))",
        ],
        &["∏"],
    );
    assert_normalizes(
        "theorem Finset.tprod_subtype (s : Finset β) (f : β → α) (L := unconditional { x // x ∈ s }) [L.LeAtTop] : ∏'[L] x : { x // x ∈ s }, f x = ∏ x ∈ s, f x := sorry",
        &[
            "tprod (fun (x : (Subtype (fun x -> x  Mem  s))) -> f x) (L)",
            "BigProd s (fun x -> f x)",
        ],
        &["∏"],
    );
}
