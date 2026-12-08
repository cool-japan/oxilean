-- An unknown tactic name, tactics OxiLean may not implement, unsolved goals, sorry.

theorem unknown_name (p : Prop) (hp : p) : p := by
  frobnicate hp
  exact hp

theorem uses_funext (f g : Nat → Nat) (h : ∀ x, f x = g x) : f = g := by
  funext x
  exact h x

theorem uses_subst (a b : Nat) (h : a = b) (p : Nat → Prop) (hb : p b) : p a := by
  subst h
  exact hb

theorem uses_exists : ∃ n : Nat, n = n := by
  exists 0

theorem uses_contradiction (p : Prop) (h : False) : p := by
  contradiction

theorem uses_exfalso (p : Prop) (h : False) : p := by
  exfalso
  exact h

theorem unsolved_two (p q : Prop) (hp : p) : p ∧ q := by
  constructor
  exact hp

theorem with_sorry (p q : Prop) (hp : p) : p ∧ q := by
  constructor
  · exact hp
  · sorry

theorem term_sorry (p : Prop) : p := sorry

theorem unsolved_in_bullet (p q : Prop) (hp : p) : p ∧ (q ∧ p) := by
  constructor
  · exact hp
  · constructor
    exact hp
