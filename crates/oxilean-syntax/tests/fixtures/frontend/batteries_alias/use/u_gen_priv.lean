import AliasT.Decl

private def pv : Nat := 1

alias pv_free := AliasT.inP

syntax (name := pvA) "#pva " ident (pv_free)? : command

#pva a in b

alias pv := AliasT.inP

syntax (name := pvB) "#pvb " ident (pv)? : command

#pvb a in b
