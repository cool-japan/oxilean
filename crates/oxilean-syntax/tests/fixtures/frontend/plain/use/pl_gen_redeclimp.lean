-- W11 S4v (sixth run, point 3), the control: a declaration of a name an imported module
-- declares is refused by Lean for certain ('has already been declared'); nothing of it
-- enters, and the free name below the toolchain's structure registers.
structure Prod where
  Glob : Nat
syntax (name := Prod.Glob) "zzP1" : term
#check (zzP1)
