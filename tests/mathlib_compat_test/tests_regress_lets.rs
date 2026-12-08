//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! Local definitions inside a statement (`let`, `have`, `letI`, `haveI`).
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and checks that the normalized text parses
//! to the end of the input.

use super::corpus::assert_parses;

#[test]
fn let_term_in_result_type_and_on_right_of_eq() {
    assert_parses("theorem map₂Right'_cons_cons : map₂Right' f (a :: as) (b :: bs) = let r := map₂Right' f as bs; (f (some a) b :: r.fst, r.snd) := sorry");
    assert_parses("theorem fastFibAux_bit_false (n : ℕ) : fastFibAux (bit false n) = let p := fastFibAux n; (p.1 * (2 * p.2 - p.1), p.2 ^ 2 + p.1 ^ 2) := sorry");
    assert_parses("theorem gcd_props : let d := gcdD a b; let w := gcdW a b; let x := gcdX a b; let y := gcdY a b; let z := gcdZ a b; let a' := gcdA' a b; let b' := gcdB' a b; w * z = succPNat (x * y) ∧ a = a' * d ∧ b = b' * d ∧ z * a' = succPNat (x * b') ∧ w * b' = succPNat (y * a') ∧ (z * a : ℕ) = x * b + d ∧ (w * b : ℕ) = y * a + d := sorry");
    assert_parses("lemma IsOrderedMonoid.mkOfCone [GroupConeClass S G] : let _ : PartialOrder G := PartialOrder.mkOfGroupCone C; IsOrderedMonoid G := sorry");
}

#[test]
fn let_term_inside_lambda_body() {
    assert_parses("theorem mapAccumr_eq_foldr {σ : Type*} (f : α → σ → σ × β) : ∀ (as : List α) (s : σ), mapAccumr f as s = List.foldr (fun a s => let r := f a s.1; (r.1, r.2 :: s.2)) (s, []) as := sorry");
    assert_parses("theorem map_mapAccumr {s : σ₂} (f₁ : β → γ) : (map f₁ (mapAccumr f₂ xs s).snd) = (mapAccumr (fun x s => let r := (f₂ x s); (r.fst, f₁ r.snd) ) xs s).snd := sorry");
    assert_parses("theorem mapAccumr_mapAccumr : mapAccumr f₁ (mapAccumr f₂ xs s₂).snd s₁ = let m := (mapAccumr (fun x s => let r₂ := f₂ x s.snd; let r₁ := f₁ r₂.snd s.fst; ((r₁.fst, r₂.fst), r₁.snd) ) xs (s₁, s₂)); (m.fst.fst, m.snd) := sorry");
}

#[test]
fn let_term_inside_binder_type() {
    assert_parses("theorem Spec.basicOpen_hom_ext {X : RingedSpace.{u}} {R : CommRingCat.{u}} {α β : X ⟶ Spec.sheafedSpaceObj R} (w : α.hom.base = β.hom.base) (h : ∀ r : R, let U := PrimeSpectrum.basicOpen r; ((CommRingCat.ofHom (algebraMap R _)) ≫ α.hom.c.app (op U)) ≫ X.presheaf.map (eqToHom (by rw [w])) = CommRingCat.ofHom (algebraMap _ _) ≫ β.hom.c.app (op U)) : α = β := sorry");
    assert_parses("theorem mapAccumr₂_redundant_pair (f : α → β → (σ × σ) → (σ × σ) × γ) (h : ∀ x y s, let s' := (f x y (s, s)).fst; s'.fst = s'.snd) : (mapAccumr₂ f xs ys (s, s)).snd = (mapAccumr₂ (fun x y (s : σ) => (f x y (s, s) |>.fst.fst, f x y (s, s) |>.snd) ) xs ys s).snd := sorry");
    assert_parses("lemma IsWeaklyRegular.prototype_perm {rs : List R} (h : IsWeaklyRegular M rs) {rs'} (h'' : rs ~ rs') (h' : ∀ a b rs', (a :: b :: rs') <+~ rs → let K := torsionBy R (M ⧸ (Ideal.ofList rs' • ⊤ : Submodule R M)) b; K = a • K → K = ⊥) : IsWeaklyRegular M rs' := sorry");
    assert_parses("theorem induction {P : ∀ (M : Type u) [AddCommGroup M] [Module R₀ M] [Module R M], Prop} (h1 : ∀ (M) [AddCommGroup M] [Module R₀ M] [Module R M] [IsScalarTower R₀ R M], let N := Ring.jacobson R • (⊤ : Submodule R M); P N → P (M ⧸ N) → P M) : P M := sorry");
}

#[test]
fn instance_lets_and_haves() {
    assert_parses("lemma comm_zero : letI d : Y _⦋1⦌ ⟶ Y _⦋0⦌ := ((alternatingFaceMapComplex C).obj Y).d 1 0; f.app (op ⦋0⦌) = hom H 0 1 ≫ d + g.app (op ⦋0⦌) := sorry");
    assert_parses("lemma skyscraperSheafAdjunction_homEquiv_apply_hom {F : Sheaf J A} {M : A} (f : Φ.presheafFiber.obj F.obj ⟶ M) : letI e : (Φ.presheafFiber.obj F.obj ⟶ M) ≃ _ := Φ.skyscraperSheafAdjunction.homEquiv F M; letI a : F.obj ⟶ Φ.skyscraperPresheaf M := (e f).hom; a = Φ.skyscraperPresheafHomEquiv f := sorry");
    assert_parses("def Fiber.algEquivAux₁ : letI Sp := Localization (algebraMapSubmonoid S p.primeCompl); letI pS := p.map (algebraMap R S); letI : Algebra S (p.Fiber S) := rightAlgebra; p.Fiber S ≃ₐ[S] Sp ⧸ pS.map (algebraMap S Sp) := sorry");
    assert_parses("lemma wedgePairing_eq_apply_topVector_smul : haveI hkl' : k + l = Fintype.card ι := by rw [hkl, finrank_eq_card_basis b]; letI bk : Basis (powersetCard ι k) R (⋀[R]^k M) := b.exteriorPower k; letI bl : Basis (powersetCard ι k) R (Dual R (⋀[R]^l M)) := (b.exteriorPower l).dualBasis.reindex (powersetCard.compl hkl') |>.groupSMul powersetCard.sign; wedgePairing vol hkl = vol b.topVector • (bk.repr.trans bl.repr.symm) := sorry");
}

#[test]
fn let_value_with_big_operator() {
    assert_parses("theorem coevaluation_apply_one : (coevaluation K V) (1 : K) = let bV := Basis.ofVectorSpace K V; ∑ i : Basis.ofVectorSpaceIndex K V, bV i ⊗ₜ[K] bV.coord i := sorry");
    assert_parses("lemma iSupIndep_rootSpace : letI := b.isLieAbelian_cartan; letI U := ⨆ (n : ι → ℕ) (_ : n ≠ 0), rootSpace H (∑ i, n i • (-b.baseSupp) i); letI V := ⨆ (n : ι → ℕ) (_ : n ≠ 0), rootSpace H (∑ i, n i • b.baseSupp i); iSupIndep ![rootSpace H 0, U, V] := sorry");
    assert_parses("lemma comap_localized₀_eq_ite (s₀ : Finset N.associatedPrimes) (q : Submodule R M) (p : N.associatedPrimes) : letI S := ⨅ q ∈ s₀, q.val.primeCompl; letI f := mkLinearMap S M; (localized₀ S f q).comap f = if p ∈ s₀ then q else ⊤ := sorry");
}

#[test]
fn let_term_inside_exists_body() {
    assert_parses("theorem exists_realize_equivSentence_iff_realize_exClosure [DecidableEq α] [Nonempty M] {φ : L.Formula α} : (∃ v : α → M, letI := (constantsOn.structure v); (Formula.equivSentence φ).Realize M) ↔ (φ.exClosure.Realize M) := sorry");
    assert_parses("lemma exists_primesOver_under_adjoin_eq_singleton_and_residueField_bijective (Q : Ideal S) [Q.IsPrime] [Module.Finite R S] [Algebra.IsUnramifiedAt R Q] : ∃ x : S, (Q.under (R[x])).primesOver S = {Q} ∧ letI := Localization.AtPrime.algebraOfLiesOver (Q.under R[x]) Q; Function.Bijective (algebraMap (Q.under (R[x])).ResidueField Q.ResidueField) := sorry");
}

#[test]
fn let_with_function_binders() {
    assert_parses("lemma iInf_maxGenEigenspace_restrict_map_subtype_eq {μ : ι → R} (i : ι) (h : ∀ j, MapsTo (f j) ((f i).maxGenEigenspace (μ i)) ((f i).maxGenEigenspace (μ i))) : letI p := (f i).maxGenEigenspace (μ i); letI q (j : ι) := maxGenEigenspace ((f j).restrict (h j)) (μ j); (⨅ j, q j).map p.subtype = ⨅ j, (f j).maxGenEigenspace (μ j) := sorry");
    assert_parses("theorem primrec_recOn' {α σ} [Primcodable α] [Primcodable σ] {c : α → Code} (hc : Primrec c) {z : α → σ} {s : α → σ} {l : α → σ} {r : α → σ} {pr : α → Code × Code × σ × σ → σ} {co : α → Code × Code × σ × σ → σ} {pc : α → Code × Code × σ × σ → σ} {rf : α → Code × σ → σ} : let PR (a) cf cg hf hg := pr a (cf, cg, hf, hg); let CO (a) cf cg hf hg := co a (cf, cg, hf, hg); let PC (a) cf cg hf hg := pc a (cf, cg, hf, hg); let RF (a) cf hf := rf a (cf, hf); let F (a : α) (c : Code) : σ := Nat.Partrec.Code.recOn c (z a) (s a) (l a) (r a) (PR a) (CO a) (PC a) (RF a); Primrec (fun a => F a (c a) : α → σ) := sorry");
}
