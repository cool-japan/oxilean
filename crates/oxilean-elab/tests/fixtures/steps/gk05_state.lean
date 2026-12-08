theorem bool_cases (b : Bool) : b = true ∨ b = false := by
  cases b
  · trace_state
    right
    rfl
  · trace_state
    left
    rfl

theorem and_assoc' (p q r : Prop) : (p ∧ q) ∧ r → p ∧ (q ∧ r) := by
  intro ⟨⟨hp, hq⟩, hr⟩
  trace_state
  exact ⟨hp, hq, hr⟩

theorem k_subst (α : Type) (a b : α) (p : α → Prop) (h : a = b) (hb : p b) : p a := by
  subst h
  trace_state
  exact hb

theorem k_simp_at (p q : Prop) (h : p ∧ True) (hq : q) : q := by
  simp at h
  trace_state
  exact hq

theorem pr (α β : Type) (x : α × β) : x = x := by
  cases x
  trace_state
  rfl

theorem u1 (u : Unit) : u = () := by
  cases u
  trace_state
  rfl

theorem nat_cases (n : Nat) : n = 0 ∨ ∃ (m : Nat), n = Nat.succ m := by
  cases n with
  | zero => trace_state; left; rfl
  | succ m => trace_state; right; exact ⟨m, rfl⟩

theorem b2 : Bool.true = true := by rfl

theorem demorgan (p q : Prop) : ¬(p ∨ q) → ¬p ∧ ¬q := by
  intro h
  constructor
  · intro hp
    exact h (Or.inl hp)
  · intro hq
    exact h (Or.inr hq)

theorem or3 (p q r : Prop) (h : p ∨ q ∨ r) : r ∨ q ∨ p := by
  rcases h with hp | hq | hr
  · right; right; exact hp
  · right; left; exact hq
  · left; exact hr

theorem eq1 (α : Type) (a b : α) (h : a = b) : b = a := by
  cases h
  trace_state
  rfl
