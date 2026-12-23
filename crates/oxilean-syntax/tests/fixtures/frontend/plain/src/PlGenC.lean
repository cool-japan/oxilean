-- W11 S4v, seventh run: a structure Lean refuses under `#guard_msgs (drop error) in` (a field
-- written twice). The module compiles, Lean holds no `XC`; the port's summary holds it with
-- the kind and the record of a structure without parents.
#guard_msgs (drop error) in
structure XC where
  a : Nat
  a : Nat
