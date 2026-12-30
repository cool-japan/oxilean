import Lean
open Lean Parser
def zzhcb2 : Nat := 1
where
  @[instance] zzicb2 : AndThen Parser := ⟨fun p q => Lean.Parser.andthen p (Lean.Parser.andthen (symbol "zz1cb2") (q ()))⟩
def zzpAcb2 : Parser := ident >> ident
syntax "fooAcb2 " zzpAcb2 : term
#check fooAcb2 abc xyz
attribute [-instance] zzhcb2.zzicb2
