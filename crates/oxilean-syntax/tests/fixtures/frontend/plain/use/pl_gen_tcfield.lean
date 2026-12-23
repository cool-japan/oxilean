-- W11 S4v, third run, item 3 (rule (g) exact by shipped data): `checkIfShadowingStructureField`
-- (`Lean/Elab/DeclModifiers.lean:256-264`) refuses `C.s` only for a flattened field `s` of a
-- structure `C`. Free names register below a toolchain inductive type that is no structure
-- (`List`), below a toolchain structure without parents (`Prod`) and with parents (`Monad`);
-- a generated kind name below `List` is taken (the shape of `List.«term_<+~_»`); an own field
-- (`Prod.fst`, a constant) and an inherited one (`Monad.map`, no constant) are refused.
syntax (name := List.free_name) "tokTa" : term
#check (tokTa)
syntax (name := Prod.free_name) "tokTb" : term
#check (tokTb)
syntax (name := Monad.free_name) "tokTc" : term
#check (tokTc)
namespace List
infixl:50 " <+~~ " => List.append
#check ([1] <+~~ [2])
end List
syntax (name := Prod.fst) "tokTd" : term
#check (tokTd)
syntax (name := Monad.map) "tokTe" : term
#check (tokTe)
