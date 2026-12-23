-- W11 S4v (rule (g), finding A-F3): `checkIfShadowingStructureField`
-- (`Lean/Elab/DeclModifiers.lean:256-264`) refuses `Monad.pure`, an inherited field of the
-- toolchain class `Monad` (no constant `Monad.pure`). Control: a free name below a definition.
syntax (name := Nat.pred.freeField) "tokF" : term
#check (tokF)
syntax (name := Monad.pure) "tokE" : term
#check (tokE)
