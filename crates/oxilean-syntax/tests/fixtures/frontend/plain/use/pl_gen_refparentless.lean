-- W11 S4v, third run: a structure whose own name Lean may have generated gets no closed
-- list. After the inductive predicate `Ev`, Lean holds the generated inductive type
-- `Ev.below` with constructors named after those of `Ev`; it refuses `structure Ev.below`
-- ("already declared"), and `Ev.below.step` is a constructor, which the closed list of a
-- structure without parents would have called free. Control: `Ev.free_name` registers.
inductive Ev : Nat → Prop where
  | zero : Ev 0
  | step : Ev n → Ev (n + 2)
structure Ev.below where
  x : Nat
syntax (name := Ev.free_name) "tokWa" : term
#check (tokWa)
syntax (name := Ev.below.step) "tokWb" : term
#check (tokWb)
