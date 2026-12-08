def f : Prop := foo_unknown

theorem g : f = f := rfl

theorem h1 (p : Prop) (hp : p) : p := hp_typo

theorem h2 (p : Prop) (hp : p) : p := h1 p hp

theorem h3 : True := sorry
