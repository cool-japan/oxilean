import AliasT.Decl

namespace AliasT

syntax (name := v1) "#v1 " ident (inQ)? (inD)? : command

alias inQ2 := inQ

syntax (name := v2) "#v2 " ident (inQ2)? : command

end AliasT

#v1 a in b in c

#v2 a in b

namespace AliasT

alias inBad := noSuchParser

alias inAmb := inP

end AliasT
