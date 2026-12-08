def nums : List Nat := [1, 2

theorem ok1 (p : Prop) (hp : p) : p := hp

theorem empty_body (p : Prop) (hp : p) : p :=

theorem ok2 (p : Prop) (hp : p) : p := by
  exact hp

theorem no_body (p : Prop) (hp : p) : p

theorem anon (p q : Prop) (hp : p) (hq : q) : p ∧ q := ⟨hp, hq

theorem commented (p : Prop) (hp : p) : p :=
  (hp -- the paren is never closed

/-- A documented neighbour. -/
theorem ok8 (p : Prop) (hp : p) : p := hp

namespace U

theorem broken_ns (p : Prop) (hp : p) : p :=
  (hp

theorem ok9 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  · exact hp
  · exact hq

end U

theorem at_eof (p : Prop) : p ∧
