-- W11 S4v (second run, point 3): a refused declaration whose members the port enters. The
-- second `structure Foo` is refused ('has already been declared', `checkNotAlreadyDeclared`,
-- `Lean/Elab/DeclModifiers.lean:29-50`): no field `Foo.y` exists, so the name is free.
structure Foo where
  x : Nat
structure Foo where
  y : Nat
syntax (name := Foo.y) "zzfooy" : term
#check (zzfooy)
