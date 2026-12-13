import AliasT.Decl

syntax (name := u1) "#u1 " ident (AliasT.inQ)? : command

syntax (name := u2) "#u2 " ident (AliasT.inR)? : command

open AliasT in
syntax (name := u3) "#u3 " ident (inQ)? : command

#check AliasT.inQ
#check AliasT.trQ
#check AliasT.inR
#check AliasT.nQ

#u1 a in b

#u2 a in b

#aliasq a in b

#aliasr a in b
