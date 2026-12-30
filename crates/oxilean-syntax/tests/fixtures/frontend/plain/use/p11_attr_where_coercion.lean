import Lean
open Lean Parser
def zzhcb4 : Nat := 1
where
  @[instance] zzccb4 : Coe String Parser := ⟨fun s => symbol (s ++ "q")⟩
def zzpBcb4 : Parser := "kw" >> ident
syntax "fooBcb4 " zzpBcb4 : term
#check fooBcb4 kw abc
attribute [-instance] zzhcb4.zzccb4
