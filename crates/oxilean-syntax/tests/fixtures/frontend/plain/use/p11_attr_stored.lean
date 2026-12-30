import Lean
open Lean Parser
def zzhcb7 (h : Nat := by exact (let rec @[instance] zzicb7 : AndThen Parser := ⟨fun p q => Lean.Parser.andthen p (Lean.Parser.andthen (symbol "zz1cb7") (q ()))⟩; 1)) : Nat := h
def zzucb7 : Nat := zzhcb7
def zzpAcb7 : Parser := ident >> ident
syntax "fooAcb7 " zzpAcb7 : term
#check fooAcb7 abc xyz
attribute [-instance] zzucb7.zzicb7
