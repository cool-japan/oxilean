-- Deep nesting of bullets and case blocks.

theorem deep_bullets (a b c d : Prop) (ha : a) (hb : b) (hc : c) (hd : d) :
    (a ∧ b) ∧ (c ∧ (d ∧ a)) := by
  constructor
  · constructor
    · exact ha
    · exact hb
  · constructor
    · exact hc
    · constructor
      · exact hd
      · exact ha

theorem deep_cases (p q r : Prop) (hp : p) (hq : q) (hr : r) : p ∧ (q ∧ r) := by
  constructor
  case left => exact hp
  case right =>
    constructor
    case right => exact hr
    case left =>
      exact hq

theorem mixed_focus (p q : Prop) (h : p ∧ q) : q ∧ p := by
  obtain ⟨hp, hq⟩ := h
  constructor
  case left =>
    · exact hq
  · exact hp

theorem next_nested (p q : Prop) (h : p ∨ q) : q ∨ p := by
  cases h
  next hp =>
    apply Or.inr
    exact hp
  next hq =>
    apply Or.inl
    exact hq
