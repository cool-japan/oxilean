import Lean
open Lean Parser
structure Tcb16 where
  n : Nat
def zzhcb16 : Nat := 1
where
  @[default_instance high] zzdcb16 (n : Nat) : OfNat Tcb16 n := ⟨⟨n⟩⟩
def zzpAcb16 : Parser := ident >> ident
syntax "fooAcb16 " zzpAcb16 : term
#check fooAcb16 abc xyz
