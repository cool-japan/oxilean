-- W11 S4v (rule (e), finding A-F1): `checkNotAlreadyDeclared` asks `isReservedName`
-- (`Lean/Elab/DeclModifiers.lean:44-46`): `Nat.pred.eq_def` is reserved below the toolchain's
-- safe definition `Nat.pred`, realized or not. The control first: a free name below it.
syntax (name := Nat.pred.freeName) "tokA" : term
#check (tokA)
syntax (name := Nat.pred.eq_def) "tokB" : term
#check (tokB)
