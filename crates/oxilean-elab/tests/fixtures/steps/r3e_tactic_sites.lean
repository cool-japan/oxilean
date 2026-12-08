theorem tag_many (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  case nope => exact hp
  case right => exact hq

theorem tag_one (p : Prop) (hp : p) : p ∧ p := by
  constructor
  case left => exact hp
  case nope => exact hp

theorem tag_none (p : Prop) (hp : p) : p := by
  exact hp
  case nope => exact hp

theorem then_none (p : Prop) (hp : p) : p := by
  exact hp
  exact hp <;> exact hp

theorem next_none (p : Prop) (hp : p) : p := by
  exact hp
  next => exact hp

theorem focus_none (p : Prop) (hp : p) : p := by
  exact hp
  · exact hp

theorem extra_exact (p : Prop) (hp : p) : p := by
  exact hp
  exact hp

theorem ctor_not_inductive (p : Prop) (hp : p) : p → p := by
  constructor

theorem left_not_inductive (p : Prop) (hp : p) : p → p := by
  left

theorem unfinished (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  · exact hp
