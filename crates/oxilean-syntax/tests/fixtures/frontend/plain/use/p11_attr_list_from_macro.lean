import Lean
open Lean Parser
macro "zztcb6" "[" a:Lean.Parser.Term.attrInstance,* "]" : term => `(let rec @[$a,*] zzicb6 : AndThen Parser := ⟨fun p q => Lean.Parser.andthen p (Lean.Parser.andthen (symbol "zz1cb6") (q ()))⟩; 1)
def zzhcb6 : Nat := zztcb6 [instance]
def zzpAcb6 : Parser := ident >> ident
syntax "fooAcb6 " zzpAcb6 : term
#check fooAcb6 abc xyz
attribute [-instance] zzhcb6.zzicb6
