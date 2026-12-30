import Lean
open Lean Parser
theorem zzhcb17 : True := trivial
where
  @[instance] zzicb17 : AndThen Parser := ⟨fun p q => Lean.Parser.andthen p (Lean.Parser.andthen (symbol "zz1cb17") (q ()))⟩
def zzpAcb17 : Parser := ident >> ident
syntax "fooAcb17 " zzpAcb17 : term
#check fooAcb17 abc xyz
attribute [-instance] zzhcb17.zzicb17
