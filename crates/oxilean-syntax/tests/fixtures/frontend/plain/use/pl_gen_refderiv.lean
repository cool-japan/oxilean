-- W11 S4v (second run, point 3): a refused structure with a `deriving` clause. The deriving
-- handler never runs: `instReprT` is free.
structure T where
  x : Nat
structure T where
  y : Nat
deriving Repr
syntax (name := instReprT) "zzirt" : term
#check (zzirt)
