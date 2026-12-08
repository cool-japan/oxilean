-- A parse error in the middle of a by block, and in the middle of the file.

theorem before_ok (p : Prop) (hp : p) : p := by
  exact hp

theorem broken_by (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  exact hp )
  exact hq

theorem after_broken (p : Prop) (hp : p) : p ∧ p := by
  constructor
  · exact hp
  · exact hp

def oops : Nat := 1 +

theorem after_oops (p : Prop) (hp : p) : p := by
  intro
  exact hp

theorem tail_ok (a b : Prop) (ha : a) (hb : b) : b ∧ a := by
  exact ⟨hb, ha⟩
