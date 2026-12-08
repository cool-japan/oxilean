theorem t01 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  · exact hp
  · exact hq
theorem t02 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by constructor <;> assumption
theorem t03 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor; exact hp; exact hq
theorem t04 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by {
  constructor
  exact hp
  exact hq }
theorem t05 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  refine ⟨?_, ?_⟩
  case left => exact hp
  case right => exact hq
theorem t06 (n : Nat) : n + 0 = n := by
  induction n with
  | zero => rfl
  | succ k ih => simp
theorem t07 (h : a ∨ b) : b ∨ a := by
  cases h with
  | inl h => exact Or.inr h
  | inr h => exact Or.inl h
theorem t08 (h : ∃ x : Nat, x = 1) : True := by
  obtain ⟨x, hx⟩ := h
  trivial
theorem t09 (h : (∃ x : Nat, x = 1) ∨ True) : True := by
  rcases h with ⟨x, hx⟩ | h
  · trivial
  · exact h
theorem t10 (a b : Nat) (h : a = b) : b = a := by
  simp only [h] at *
theorem t11 (a b : Nat) (h : a = b) : b = a := by
  rw [← h]
theorem t12 (p : Prop) (hp : p) : p := by
  first | rfl | exact hp
theorem t13 : True ∧ True := by
  repeat constructor
theorem t14 (n : Nat) : n = n := by
  have h : n = n := by
    rfl
  exact h
theorem t15 (a b : Nat) (h : a ≤ b) : a < b + 1 := by omega
theorem t16 : 2 + 2 = 4 := by decide
theorem t17 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  next => exact hp
  next => exact hq
theorem t18 (a b : Nat) : a + b = b + a := by
  conv => lhs; rw [Nat.add_comm]
theorem t19 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  focus
    exact hp
  all_goals exact hq
theorem t20 (n : Nat) : n = n := by
  show n = n
  exact rfl
theorem t21 (p : Prop) (hp : p) : p ∧ p := by
  exact ⟨by exact hp, by
    exact hp⟩
theorem t22 (a b : Nat) (h : a = b) : b = a := by
  calc b = a := h.symm
theorem t23 (p q : Prop) (h : p → q) (hp : p) : q := by
  apply h
  exact hp
theorem t24 (p q : Prop) : p → q → p := by
  intro hp _
  exact hp
theorem t25 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  all_goals
    first
    | exact hp
    | exact hq
theorem t26 (n : Nat) : 0 + n = n := by
  induction n
  case zero => rfl
  case succ k ih => omega
theorem t27 (x : Nat) : x = x := by
  match x with
  | 0 => rfl
  | _ + 1 => rfl
theorem t28 (h : 1 = 2) : False := by
  contradiction
theorem t29 (p : Prop) [Decidable p] : p ∨ ¬p := by
  by_cases h : p
  · left; exact h
  · right; exact h
theorem t30 : True := by
  try simp
  trivial
theorem t31 (a : Nat) : a = a := by
    exact
      rfl
theorem t32 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  · exact hp
  ·
    exact hq
theorem t33 (f : Nat → Nat) (h : ∀ x, f x = x) : f 2 = 2 := by
  simp [h]
theorem t34 (a : Nat) : a + 0 = a := by
  simp?
theorem t35 : True := by exact (by trivial)
theorem t36 (a b : Nat) (h : a = b) : a + 1 = b + 1 := by
  subst h; rfl
theorem t37 : ∀ n : Nat, n = n := by
  intro n; induction n <;> rfl
theorem t38 (p : Prop) (hp : p) : p := by
  exact hp
  done
theorem t39 (xs : List Nat) : xs ++ [] = xs := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    simp
