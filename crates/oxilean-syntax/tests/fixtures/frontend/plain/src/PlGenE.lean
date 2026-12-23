-- W11 S4v, seventh run: a `protected` structure Lean refuses under `#guard_msgs (drop error)
-- in` (a field written twice). The module compiles, Lean holds no `XP.Char`; the port's
-- summary holds it, with the `protected` flag of its text.
#guard_msgs (drop error) in
protected structure XP.Char where
  a : Nat
  a : Nat
