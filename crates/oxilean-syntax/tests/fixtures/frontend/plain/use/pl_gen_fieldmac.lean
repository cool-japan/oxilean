-- A macro in the type or the default of a field changes no parent (Lean elaborates the parents
-- first): the record stays, and `R.go` is free.
structure P where
  a : Nat
macro "tyn! " : term => `(Nat)
structure R extends P where
  c : tyn!
  d : Nat := (3 : tyn!)
syntax (name := R.go) "zz1" : term
macro_rules | `(zz1) => `(3)
example : Nat := zz1
