-- W11 S4v, third run, third instance: the matcher of a PRIVATE definition is a private name
-- (`_private.<module>.0.g.match_1`), and `checkNotAlreadyDeclared`
-- (`Lean/Elab/DeclModifiers.lean:47-49`) refuses the public `g.match_1`; a free name below
-- the private definition registers.
private def g (n : Nat) : Nat := match n with | 0 => 1 | _ => 2
syntax (name := g.free_name) "tokXa" : term
#check (tokXa)
syntax (name := g.match_1) "tokXb" : term
#check (tokXb)
