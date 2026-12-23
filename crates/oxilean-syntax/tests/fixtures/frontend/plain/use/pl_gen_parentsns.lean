-- W11 S4v, third run, item 2 (the parent is resolved in the scope of the command): `structure
-- N.B extends C` is elaborated inside `namespace N` (`expandDeclNamespace?`,
-- `Lean/Elab/Declaration.lean:90-100,150-158`), so its parent is `N.C` (field `y`), not the
-- root `C` (field `x`): `N.B.x` and a free name register, the inherited field `N.B.y` is
-- refused.
structure C where
  x : Nat
namespace N
structure C where
  y : Nat
end N
structure N.B extends C where
  b : Nat
syntax (name := N.B.x) "tokNa" : term
#check (tokNa)
syntax (name := N.B.free_name) "tokNb" : term
#check (tokNb)
syntax (name := N.B.y) "tokNc" : term
#check (tokNc)
