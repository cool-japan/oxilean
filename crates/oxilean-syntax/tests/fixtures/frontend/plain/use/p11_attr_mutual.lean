import Lean
open Lean Parser
mutual
def zzhcb11 : Nat := 1
where
  @[instance] zzicb11 : AndThen Parser := ⟨fun p q => Lean.Parser.andthen p (Lean.Parser.andthen (symbol "zz1cb11") (q ()))⟩
end
def zzpAcb11 : Parser := ident >> ident
syntax "fooAcb11 " zzpAcb11 : term
#check fooAcb11 abc xyz
attribute [-instance] zzhcb11.zzicb11
