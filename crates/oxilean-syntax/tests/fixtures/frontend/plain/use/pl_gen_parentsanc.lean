-- W11 S4v, third run, item 2: the subobject projection of an ancestor is a flattened field:
-- `D.toA` (through the subobject `toB`) is refused although no constant `D.toA` exists.
structure A where
  a : Nat
structure B extends A where
  b : Nat
structure D extends B where
  d : Nat
syntax (name := D.toE) "tokRa" : term
#check (tokRa)
syntax (name := D.toA) "tokRb" : term
#check (tokRb)
