-- A tactic failing first, last, and inside every kind of nesting. ★🦀
-- 編集 🦀 é

theorem fail_first (p q : Prop) (hp : p) : p ∧ q := by
  exact hp
  constructor
  exact hp

theorem fail_last (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  exact hp
  exact hq

theorem fail_in_deep_bullet (a b c : Prop) (ha : a) (hb : b) (hc : c) : a ∧ (b ∧ c) := by
  constructor
  · exact ha
  · constructor
    · exact ha
    · exact hc

theorem fail_in_case (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  case left => exact hq
  case right => exact hq

theorem fail_in_have3 (p q : Prop) (hp : p) (hq : q) : p := by
  have h : q := by
    have h' : p := by
      exact hq
    exact hq
  exact hp

theorem fail_in_first (p : Prop) (hp : p) : p := by
  first
  | exact True.intro
  | exact Nat.zero

theorem fail_in_nested_by (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  exact /- 🦀 -/ ⟨by exact hq, hq⟩

theorem fail_in_next (p q : Prop) (h : p ∨ q) : p := by
  cases h
  next hp => exact hp
  next hq => exact hq
