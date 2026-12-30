import Lean
open Lean Parser
def zzhcb1 : Nat := 1
where
  @[inline] zzicb1 (n : Nat) : Nat := n
def zzgcb1 : Nat :=
  let rec @[inline] zzjcb1 (n : Nat) : Nat := n
  1
def zzpAcb1 : Parser := ident >> ident
syntax "fooAcb1 " zzpAcb1 : term
example (abc xyz : Nat) := fooAcb1 abc xyz
