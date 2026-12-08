-- CRLF line ends, a byte-order mark, and no newline at the end.

theorem crlf_one (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  · exact hp
  · exact hq

theorem crlf_two (α : Prop) (hα : α) : α ∨ False := by
  left
  exact hα