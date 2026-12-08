theorem o1 (p : Prop) (hp : p) : p := by
  fail <|> exact hp

theorem o2 (p : Prop) (hp : p) : p := by
  skip <|> exact hp
  trace_state
  exact hp

theorem o3 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor <;> (exact hp <|> exact hq)
