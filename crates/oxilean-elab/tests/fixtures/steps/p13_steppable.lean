-- Tactics of OxiLean's structured table that no other fixture compares (GK-B01).

theorem t_admit (p : Prop) : p := by
  admit

theorem t_rename (p q : Prop) : p → q → p := by
  intro _ _
  rename_i hp hq
  exact hp

theorem t_rewrite (a b : Nat) (h : a = b) (p : Nat → Prop) (hb : p b) : p a := by
  rewrite [h]
  exact hb

theorem t_rewrite_rev (a b : Nat) (h : a = b) : b = a := by
  rewrite [h]
  rfl
