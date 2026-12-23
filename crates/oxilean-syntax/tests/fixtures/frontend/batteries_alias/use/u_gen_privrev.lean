import AliasT.Decl

def pb : Nat := 1

private alias pb_free := AliasT.inP

syntax (name := pbA) "#pba " ident (pb_free)? : command

#pba a in b

private alias pb := AliasT.inP

syntax (name := pbB) "#pbb " ident (pb)? : command

#pbb a in b
