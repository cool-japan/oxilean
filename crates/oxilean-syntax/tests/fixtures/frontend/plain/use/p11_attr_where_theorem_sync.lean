import Lean
open Lean Parser
set_option Elab.async false in
theorem zzhcb13 : True := trivial
where
  @[instance] zzicb13 : AndThen Parser := ⟨fun p q => Lean.Parser.andthen p (Lean.Parser.andthen (symbol "zz1cb13") (q ()))⟩
def zzpAcb13 : Parser := ident >> ident
syntax "fooAcb13 " zzpAcb13 : term
#check fooAcb13 abc xyz
attribute [-instance] zzhcb13.zzicb13
