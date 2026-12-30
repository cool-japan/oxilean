import Lean
open Lean Parser
variable (h : Nat := by exact (let rec @[instance] zzicb8 : AndThen Parser := ⟨fun p q => Lean.Parser.andthen p (Lean.Parser.andthen (symbol "zz1cb8") (q ()))⟩; 1))
def zzucb8 : Nat := h
def zzvcb8 : Nat := zzucb8
def zzpAcb8 : Parser := ident >> ident
syntax "fooAcb8 " zzpAcb8 : term
#check fooAcb8 abc xyz
