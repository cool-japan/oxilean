theorem a1 (p : Prop) (hp : p) : p :=
  have h : p := hp
  h

theorem a2 (p q : Prop) (hp : p) (hq : q) : p ∧ q :=
  have h1 : p := hp
  have h2 : q := hq
  ⟨h1, h2⟩

def a3 (n : Nat) : Nat :=
  let m := n
  m

theorem a4 (p : Prop) (hp : p) : p :=
  suffices h : p from h
  hp

theorem a5 (p q : Prop) (hq : q) (h : q → p) : q → p :=
  suffices hp : True → p from fun _ => hp trivial
  fun _ => by
  exact h hq

theorem a6 (p : Prop) (hp : p) : p :=
  have : p := hp
  this

theorem a7 (p q : Prop) (hp : p) (f : p → q) : q :=
  have h : q := f
    hp
  h

theorem a8 (p : Prop) (hp : p) : p :=
  have h : p := by
    exact hp
  by exact h

theorem m1 (p : Prop) (hp : p) : p := by
  have h : p := hp
  exact h

theorem m2 (p : Prop) (hp : p) : p := by
  suffices h : p from h
  exact hp

theorem m3 (n : Nat) : n = n := by
  let m := n
  rfl

theorem m4 (p : Prop) (hp : p) : p := by
  exact have h : p := hp
    h

def s1 : Nat := have h : Nat := 1 + 1 show Nat from h

theorem after_s1 (p : Prop) (hp : p) : p := by
  exact hp
