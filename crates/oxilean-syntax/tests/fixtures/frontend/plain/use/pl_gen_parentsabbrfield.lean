-- W11 S4v, fourth run: the extending clause where the port cannot place the parent (an
-- abbreviation that unfolds to a structure, `Lean/Elab/Structure.lean:877`): no record of the
-- structure, so only the extending set of rule (a) (`note_extending`, from the written
-- `extends`) puts its inherited field in doubt. Lean refuses `F.a`
-- (`checkIfShadowingStructureField`, `Lean/Elab/DeclModifiers.lean:256-264`).
structure A where
  a : Nat
abbrev A' := A
structure F extends A' where
  f : Nat
syntax (name := F.a) "tokVc" : term
#check (tokVc)
