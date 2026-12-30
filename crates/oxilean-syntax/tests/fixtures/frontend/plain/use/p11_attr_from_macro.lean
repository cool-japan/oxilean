import Lean
open Lean Parser
macro "zztcb5" : term => `(let rec @[instance] zzicb5 : AndThen Parser := ⟨fun p q => Lean.Parser.andthen p (Lean.Parser.andthen (symbol "zz1cb5") (q ()))⟩; 1)
def zzhcb5 : Nat := zztcb5
def zzpAcb5 : Parser := ident >> ident
syntax "fooAcb5 " zzpAcb5 : term
#check fooAcb5 abc xyz
attribute [-instance] zzhcb5.zzicb5
