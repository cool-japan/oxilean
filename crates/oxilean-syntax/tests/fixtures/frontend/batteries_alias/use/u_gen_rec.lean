import AliasT.Decl

structure GS where
  x : Nat

alias GS.free_name := AliasT.inP

syntax (name := gsA) "#gsa " ident (GS.free_name)? : command

#gsa a in b

alias GS.rec := AliasT.inP

syntax (name := gsB) "#gsb " ident (GS.rec)? : command

#gsb a in b
