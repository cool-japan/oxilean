-- An unterminated block comment in the middle of the file.

theorem first_ok (p : Prop) (hp : p) : p := by
  exact hp

theorem second (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  /- this comment never ends
  exact hp
  exact hq

theorem never_seen (p : Prop) (hp : p) : p := by
  exact hp
