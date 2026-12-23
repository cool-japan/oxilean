-- W11 S4v, third run, item 2 in a `mutual` block: a structure of a block with a parent gets
-- its fields from the parent as outside a block (the tracker elaborates the declarations of
-- the block one by one and computes the structure's record): a free name registers below
-- `MS`, the inherited field `MS.p` is refused (`checkIfShadowingStructureField`,
-- `Lean/Elab/DeclModifiers.lean:256-264`).
structure P0 where
  p : Nat
mutual
structure MS extends P0 where
  next : Option MT
inductive MT where
  | mk : List MS → MT
end
syntax (name := MS.free_name) "tokSa" : term
#check (tokSa)
syntax (name := MT.free_name) "tokSb" : term
#check (tokSb)
syntax (name := MS.p) "tokSc" : term
#check (tokSc)
