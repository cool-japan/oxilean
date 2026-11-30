//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! Pattern matching and block terms inside a statement (`match`, `fun |`,
//! `do`, `calc`).
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and checks that the normalized text parses
//! to the end of the input with the block term intact: its structural
//! tokens are kept, and the statement is not cut down to `_ := sorry` or a
//! set literal.

use super::corpus::assert_normalizes;

/// What a lost block term leaves behind.
const LOST: [&str; 2] = ["_ := sorry", "singleton"];

fn absent<'a>(more: &[&'a str]) -> Vec<&'a str> {
    LOST.iter().copied().chain(more.iter().copied()).collect()
}

#[test]
fn match_in_the_type_keeps_its_alternatives() {
    assert_normalizes(
        "theorem lookmap_cons {a : α} {l : List α} : (a :: l).lookmap f = match f a with | none => a :: l.lookmap f | some b => b :: l := sorry",
        &["match f a with | none =>", "| some b =>"],
        &absent(&[]),
    );
}

#[test]
fn match_on_numerals_keeps_every_alternative() {
    assert_normalizes(
        "theorem xor_range (n : ℕ) : (List.range (n + 1)).foldl (· ^^^ ·) 0 = match Fin.ofNat 4 n with | 0 => n | 1 => 1 | 2 => n + 1 | 3 => 0 := sorry",
        &["with | 0 => ( n ) | 1 => ( 1 ) | 2 => ( n + 1 ) | 3 => ( 0 ) := sorry"],
        &absent(&[]),
    );
}

#[test]
fn match_with_motive_and_several_scrutinees() {
    assert_normalizes(
        "theorem fastGrowing_def {o : ONote} {x} (e : fundamentalSequence o = x) : fastGrowing o = match (motive := (x : Option ONote ⊕ (ℕ → ONote)) → FundamentalSequenceProp o x → ℕ → ℕ) x, e ▸ fundamentalSequence_has_prop o with | Sum.inl none, _ => Nat.succ | Sum.inl (some a), _ => fun i => (fastGrowing a)^[i] i | Sum.inr f, _ => fun i => fastGrowing (f i) i := sorry",
        &["match (motive :=", "fundamentalSequence_has_prop o with |", "none, _ =>", "f, _ =>"],
        &absent(&[]),
    );
}

#[test]
fn leading_dot_constructor_patterns_keep_their_dot() {
    assert_normalizes(
        "theorem cmp_veblen : cmp (veblen o₁ a) (veblen o₂ b) = match cmp o₁ o₂ with | .eq => cmp a b | .lt => cmp a (veblen o₂ b) | .gt => cmp (veblen o₁ a) b := sorry",
        &["| .eq => ( cmp a b )", "| .lt =>", "| .gt =>"],
        &absent(&[]),
    );
}

#[test]
fn match_inside_a_lambda_keeps_its_bars() {
    assert_normalizes(
        "lemma diag2_coe (a : F) (ha : a ≠ 0) : (diag2 a ha).val = diagonal (fun i ↦ match i with | 0 => a|1 => a⁻¹) := sorry",
        &["match i with | 0 => ( a) | 1 =>"],
        &absent(&["AbsVal"]),
    );
}

#[test]
fn match_under_a_quantifier_keeps_its_patterns() {
    assert_normalizes(
        "theorem FriendlyOperation.exists_fixed_point (F : β → Option (α × γ × β)) (op : γ → Seq α → Seq α) [h : FriendlyOperationClass op] : ∃ f : β → Seq α, ∀ b : β, match F b with | none => f b = nil | some (a, c, b') => f b = Seq.cons a (op c (f b')) := sorry",
        &["match F b with | none => ( f b = nil ) | some (a, c, b') =>"],
        &absent(&[]),
    );
}

#[test]
fn pattern_lambda_with_a_match_body() {
    assert_normalizes(
        "theorem toList'_nil (l : List α) : Computation.corec (fun ⟨l, s⟩ => match Seq.destruct s with | none => Sum.inl l.reverse | some (none, s') => Sum.inr (l, s') | some (some a, s') => Sum.inr (a::l, s')) (l, nil) = Computation.pure l.reverse := sorry",
        &["fun (l, s) => match", "| some (none, s') =>", "| some (some a, s') =>"],
        &absent(&[]),
    );
}

#[test]
fn fun_with_alternatives_keeps_its_patterns() {
    assert_normalizes(
        "lemma append_def {n m : Nat} : (HAppend.hAppend : Vector α n → Vector α m → Vector α (n + m)) = fun | ⟨l₁, h₁⟩, ⟨l₂, h₂⟩ => ⟨l₁ ++ l₂, by simp [*]⟩ := sorry",
        &["= fun | (l1, h1), (l2, h2) =>"],
        &absent(&["fun := sorry"]),
    );
}

#[test]
fn braced_do_block_keeps_its_items() {
    assert_normalizes(
        "theorem eval_prec_succ (cf cg : Code) (a k : ℕ) : eval (prec cf cg) (Nat.pair a (Nat.succ k)) = do {let ih ← eval (prec cf cg) (Nat.pair a k); eval cg (Nat.pair a (Nat.pair k ih))} := sorry",
        &["= do { let ih <- ( eval", "; (eval cg", ") }"],
        &absent(&[]),
    );
}

#[test]
fn do_block_inside_lambdas_keeps_its_bind() {
    assert_normalizes(
        "theorem prec' {f g h} (hf : Nat.Partrec f) (hg : Nat.Partrec g) (hh : Nat.Partrec h) : Nat.Partrec fun a => (f a).bind fun n => n.rec (g a) fun y IH => do {let i ← IH; h (Nat.pair a (Nat.pair y i))} := sorry",
        &["do { let i <- ( IH) ; (h"],
        &absent(&[]),
    );
}

#[test]
fn unbraced_do_block_keeps_every_item() {
    assert_normalizes(
        "theorem mmap_cons {m} [Monad m] {α β} (f : α → m β) (a) : ∀ {n} (v : Vector α n), mmap f (a ::ᵥ v) = do let h' ← f a; let t' ← mmap f v; pure (h' ::ᵥ t') := sorry",
        &["= do let h' <- ( f a) ; let t' <- ( mmap f v) ; (pure"],
        &absent(&[]),
    );
}

#[test]
fn braced_do_block_with_layout_separators() {
    assert_normalizes(
        "theorem cons_eval (f fs) : (cons f fs).eval = fun v => do { let n ← Code.eval f v; let ns ← Code.eval fs v; pure (n.headI :: ns) } := sorry",
        &["do { let n <- (", "; let ns <- (", "; (pure"],
        &absent(&[]),
    );
}

#[test]
fn nested_action_in_a_do_block() {
    assert_normalizes(
        "theorem psub_add (m n k) : psub m (n + k) = (do psub (← psub m n) k) := sorry",
        &["(do (psub (<- psub m n) k) )"],
        &absent(&["= (sorry"]),
    );
}

#[test]
fn calc_chain_keeps_its_steps() {
    assert_normalizes(
        "theorem ofFn_mul {m n} (f : Fin (m * n) → α) : List.ofFn f = List.flatten (List.ofFn fun i : Fin m => List.ofFn fun j : Fin n => f ⟨i * n + j, calc ↑i * n + j < (i + 1) * n := (Nat.add_lt_add_left j.prop _).trans_eq (by rw [Nat.add_mul, Nat.one_mul]); _ ≤ _ := Nat.mul_le_mul_right _ i.prop⟩) := sorry",
        &["calc (", "< (i + 1) * n ) := (", "; ( _ ≤ _ ) := ("],
        &absent(&[]),
    );
}

#[test]
fn destructuring_let_in_a_lambda() {
    assert_normalizes(
        "lemma disjiUnion_cons (a : α) (s : Finset α) (ha : a ∉ s) (f : α → Finset β) (H) : disjiUnion (cons a s ha) f H = (f a).disjUnion ((s.disjiUnion f) fun _ hb _ hc ↦ H (mem_cons_of_mem hb) (mem_cons_of_mem hc)) (disjoint_left.2 fun _ hb h ↦ let ⟨_, hc, h⟩ := mem_disjiUnion.mp h; disjoint_left.mp (H (mem_cons_self a s) (mem_cons_of_mem hc) (ne_of_mem_of_not_mem hc ha).symm) hb h) := sorry",
        &["let (_, hc, h) :="],
        &absent(&[]),
    );
}

// Synthetic shapes (not Mathlib declarations): a term that another pass
// extends to the end of its bracket (`if … else`, `∃`, `∑`) in a right-hand
// side, `do` item or `calc` proof that is followed by more alternatives,
// items or steps.

#[test]
fn if_then_else_in_a_right_hand_side_stops_at_the_next_alternative() {
    assert_normalizes(
        "theorem t1 : f = match x with | 0 => if c then a else b | _ => d := sorry",
        &["| 0 => ( (ite c a b)) | _ => ( d )"],
        &absent(&[]),
    );
}

#[test]
fn if_then_else_as_a_do_item_stops_at_the_next_item() {
    assert_normalizes(
        "theorem t2 : f = do let y ← g; if c then a else b; pure y := sorry",
        &["; ((ite c a b)) ; (pure y )"],
        &absent(&[]),
    );
    assert_normalizes(
        "theorem do_if (f : α → m β) : g = do if c then f a else f b; pure x := sorry",
        &["do ((ite c (f a) (f b))) ; (pure x )"],
        &absent(&[]),
    );
}

#[test]
fn if_then_else_as_a_calc_proof_stops_at_the_next_step() {
    assert_normalizes(
        "theorem t3 : f = calc a = b := if c then p else q; _ = d := r := sorry",
        &[":= ( (ite c p q)) ; ( _ = d ) := ("],
        &absent(&[]),
    );
}

#[test]
fn binders_in_a_right_hand_side_stop_at_the_next_alternative() {
    assert_normalizes(
        "theorem t7 : f = match x with | 0 => ∃ y, y = 1 | _ => d := sorry",
        &["( Exists (fun y -> y = 1)) | _ => ( d )"],
        &absent(&[]),
    );
    assert_normalizes(
        "theorem t12 : f = match x with | 0 => ∑ i ∈ s, g i | _ => d := sorry",
        &["BigSum s (fun i -> g i)) | _ => ( d )"],
        &absent(&[]),
    );
}
