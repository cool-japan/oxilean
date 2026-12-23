-- W11 S4v, third run, item 2 (the parent is resolved in the scope of the command): after
-- `export X (P)` the parent `P` of `R` is the alias of `X.P`: a free name below `R`
-- registers, the inherited field `R.p` is refused (`checkIfShadowingStructureField`,
-- `Lean/Elab/DeclModifiers.lean:256-264`).
namespace X
structure P where
  p : Nat
end X
export X (P)
structure R extends P where
  r : Nat
syntax (name := R.free_name) "tokEa" : term
#check (tokEa)
syntax (name := R.p) "tokEb" : term
#check (tokEb)
