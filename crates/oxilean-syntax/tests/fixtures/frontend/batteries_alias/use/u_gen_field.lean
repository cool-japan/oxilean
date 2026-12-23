import AliasT.Decl

structure GQ where
  x : Nat

structure GP extends GQ where
  y : Nat

alias GP.free_name := AliasT.inP

syntax (name := gpA) "#gpa " ident (GP.free_name)? : command

#gpa a in b

alias GP.x := AliasT.inP

syntax (name := gpB) "#gpb " ident (GP.x)? : command

#gpb a in b
