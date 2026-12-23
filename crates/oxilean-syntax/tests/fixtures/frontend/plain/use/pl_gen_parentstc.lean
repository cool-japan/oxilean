-- W11 S4v, third run, items 2 and 3: a toolchain structure as parent: its flattened fields
-- come from the shipped structure table. `G.toString` (the field of `ToString`, inherited
-- through the subobject `toToString`) is refused; the control `G.free_name` registers.
structure B where
  b : Nat
structure G (α : Type) extends ToString α, B where
  g : α
syntax (name := G.free_name) "tokSa" : term
#check (tokSa)
syntax (name := G.toString) "tokSb" : term
#check (tokSb)
