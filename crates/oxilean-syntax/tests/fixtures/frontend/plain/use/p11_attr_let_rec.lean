import Lean
open Lean Parser
def zzhcb3 : Nat :=
  let rec @[instance] zzicb3 : AndThen Parser := ⟨fun p q => Lean.Parser.andthen p (Lean.Parser.andthen (symbol "zz1cb3") (q ()))⟩
  1
def zzpAcb3 : Parser := ident >> ident
syntax "fooAcb3 " zzpAcb3 : term
#check fooAcb3 abc xyz
attribute [-instance] zzhcb3.zzicb3
