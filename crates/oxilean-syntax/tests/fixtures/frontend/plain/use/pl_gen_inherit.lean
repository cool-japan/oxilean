-- W11 S4t (group R3, the narrowing of rule (a)): `checkIfShadowingStructureField`
-- (`Lean/Elab/DeclModifiers.lean:256-264`, called by `mkDeclName`) refuses a declaration
-- `S.X` when `X` is a field of the structure `S` in `getStructureFieldsFlattened`, inherited
-- fields included: no constant `S.X` need exist. The control first: below a structure without
-- `extends`, an uppercase name is free and registers.
structure Q where
  q : Nat
syntax (name := Q.Free) "zzqfree" : term
#check zzqfree
structure P where
  X : Nat
structure S extends P where
  y : Nat
syntax (name := S.X) "zzx" : term
#check zzx
