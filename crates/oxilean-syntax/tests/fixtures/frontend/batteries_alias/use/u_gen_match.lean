import AliasT.Decl

def dm (n : Nat) : Nat :=
  match n with
  | 0 => 1
  | _ => 2

alias dm.free_name := AliasT.inP

syntax (name := dmA) "#dma " ident (dm.free_name)? : command

#dma a in b

alias dm.match_1 := AliasT.inP

syntax (name := dmB) "#dmb " ident (dm.match_1)? : command

#dmb a in b
