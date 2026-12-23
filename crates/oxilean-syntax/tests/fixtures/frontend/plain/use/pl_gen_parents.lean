-- W11 S4v, third run, item 2 (inherited fields from written parents): below a structure with
-- parents Lean refuses the flattened fields (`getStructureFieldsFlattened`: the subobject
-- projections and the inherited fields, `checkIfShadowingStructureField`,
-- `Lean/Elab/DeclModifiers.lean:256-264`) and the projection of a copied parent (a constant);
-- every other name registers: a free lowercase and uppercase name below a diamond, `E.toA`
-- below a structure whose parent projection has a written name, a free name below a
-- structure with a toolchain class as parent. Then the inherited field `D.a` (no constant).
structure A where
  a : Nat
structure B extends A where
  b : Nat
structure C extends A where
  c : Nat
structure D extends B, C where
  d : Nat
structure E extends h : A where
  a := 5
  e : Nat
structure G (α : Type) extends ToString α, B where
  g : α
syntax (name := D.free_name) "tokPa" : term
#check (tokPa)
syntax (name := D.Free) "tokPb" : term
#check (tokPb)
syntax (name := E.toA) "tokPc" : term
#check (tokPc)
syntax (name := E.free_name) "tokPd" : term
#check (tokPd)
syntax (name := G.free_name) "tokPe" : term
#check (tokPe)
syntax (name := D.a) "tokPf" : term
#check (tokPf)
