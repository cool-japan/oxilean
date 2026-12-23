-- W11 S4v (sixth run, point 3): the refusal of a second declaration is not concluded from a
-- constant of the file. Lean refuses the first `structure X` (a field written twice), accepts
-- the second one and then refuses the name `X.Glob` (a field of the structure it holds).
structure X where
  x : Nat
  x : Nat
structure X where
  Glob : Nat
syntax (name := X.Glob) "zzD1" : term
#check (zzD1)
#check @X.Glob
