-- W11 S4v, third run, third instance: the names Lean generates below a PRIVATE constant are
-- private names (`_private.<module>.0.PS.casesOn`), and `checkNotAlreadyDeclared`
-- (`Lean/Elab/DeclModifiers.lean:47-49`) refuses the public name of the same user name
-- ("a private declaration `PS.casesOn` has already been declared"); a free name below the
-- private structure registers.
private structure PS where
  x : Nat
syntax (name := PS.free_name) "tokWa" : term
#check (tokWa)
syntax (name := PS.casesOn) "tokWb" : term
#check (tokWb)
