-- W11 S4v, third run, item 2 (the parent is resolved in the scope of the command): under
-- `open X in` the parent `P` of `Q` is `X.P`: a free name below `Q` registers, the inherited
-- field `Q.p` is refused (`checkIfShadowingStructureField`,
-- `Lean/Elab/DeclModifiers.lean:256-264`).
namespace X
structure P where
  p : Nat
end X
open X in
structure Q extends P where
  q : Nat
syntax (name := Q.free_name) "tokOa" : term
#check (tokOa)
syntax (name := Q.p) "tokOb" : term
#check (tokOb)
