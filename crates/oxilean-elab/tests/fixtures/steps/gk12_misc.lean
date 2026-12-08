theorem m1 (p q : Prop) (hp : p) (hpq : p → q) : q :=
  suffices h : p by exact hpq h
  hp

theorem m2 (p q : Prop) (hp : p) (hpq : p → q) : q :=
  suffices h : p by exact hpq h
  hpq

theorem m3 (p : Prop) (hp : p) : p := by
  skip <|> exact hp

theorem m4 (p : Prop) (hp : p) : p := by
  show p by exact hp

theorem m5 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  repeat assumption

theorem m6 (p q : Prop) (hp : p) : p ∨ q := by
  first | right; assumption | left; assumption

theorem m7 (p : Prop) (hp : p) : p := by
  try exact foo_unknown
  exact hp

theorem m8 (a b : Nat) (h : a = b) : b = a := by
  rw [h]

theorem m9 (a b : Nat) (h : a = b) : b = a := by
  rw [← h]

theorem m10 (p q : Prop) (hq : q) : p → q := by
  intro _
  exact hq

theorem m11 (p q : Prop) (h : p ∧ q) : q ∧ p := by
  constructor <;> first | exact h.1 | exact h.2

theorem m12 (p q : Prop) (h : p ∧ q) : q ∧ p := by
  apply And.intro
  exact h.2
  exact h.1

theorem m13 (p q : Prop) (h : p ∧ q) : q ∧ p := by
  refine ⟨?a, ?b⟩
  case b => exact h.1
  case a => exact h.2

theorem m14 (p : Prop) (h : p) : p ∧ p := by
  exact ⟨by assumption, by assumption⟩

theorem m15 (p q : Prop) : p ∧ q → q := by
  intro ⟨_, hq⟩
  exact hq

theorem m16 (p q : Prop) (h : p ∧ q) : q := by
  have ⟨_, hq⟩ := h
  exact hq

theorem m17 (p : Prop) (h : p) : p := by
  exact (h)
  done

theorem m18 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  exact And.intro hp hq
  exact hp
