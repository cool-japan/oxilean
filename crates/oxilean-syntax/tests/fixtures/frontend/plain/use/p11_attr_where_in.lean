import Lean
open Lean Parser
open Lean in
def zzhcb12 : Nat := 1
where
  @[instance] zzicb12 : AndThen Parser := ⟨fun p q => Lean.Parser.andthen p (Lean.Parser.andthen (symbol "zz1cb12") (q ()))⟩
def zzpAcb12 : Parser := ident >> ident
syntax "fooAcb12 " zzpAcb12 : term
#check fooAcb12 abc xyz
attribute [-instance] zzhcb12.zzicb12
