import AliasT.Decl

alias Nat.pred.freeName := AliasT.inP

syntax (name := rsA) "#rsa " ident (Nat.pred.freeName)? : command

#rsa a in b

alias Nat.pred.eq_def := AliasT.inP

syntax (name := rsB) "#rsb " ident (Nat.pred.eq_def)? : command

#rsb a in b
