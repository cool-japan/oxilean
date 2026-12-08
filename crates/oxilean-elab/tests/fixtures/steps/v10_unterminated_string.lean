-- An unterminated string literal.

theorem fine (p : Prop) (hp : p) : p := by
  exact hp

def greeting : String := "hello, world

theorem also_fine (p : Prop) (hp : p) : p ∧ p := by
  exact ⟨hp, hp⟩
