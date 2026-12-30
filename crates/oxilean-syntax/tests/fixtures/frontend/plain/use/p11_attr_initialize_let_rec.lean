import Lean
open Lean Parser
initialize zzncb10 : Nat ← do
  let rec @[instance] zzicb10 : AndThen Parser := ⟨fun p q => Lean.Parser.andthen p (Lean.Parser.andthen (symbol "zz1cb10") (q ()))⟩
  pure 1
def zzpAcb10 : Parser := ident >> ident
syntax "fooAcb10 " zzpAcb10 : term
#check fooAcb10 abc xyz
