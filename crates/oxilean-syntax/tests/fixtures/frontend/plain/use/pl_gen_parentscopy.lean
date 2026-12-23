-- W11 S4v, third run, item 2: the diamond `D extends B, C` over `A`: `C` cannot be a subobject
-- (its field `a` is there already, `Lean/Elab/Structure.lean:822-826`), its new field `c` is
-- copied and its projection `D.toC` is a constant made by `mkCoercionToCopiedParent`
-- (`:1410-1441`), not a flattened field: Lean answers 'has already been declared'. Before it
-- the control `D.toD` registers.
structure A where
  a : Nat
structure B extends A where
  b : Nat
structure C extends A where
  c : Nat
structure D extends B, C where
  d : Nat
syntax (name := D.toD) "tokQa" : term
#check (tokQa)
syntax (name := D.toC) "tokQb" : term
#check (tokQb)
