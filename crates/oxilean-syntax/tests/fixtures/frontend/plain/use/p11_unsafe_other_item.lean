import Lean
section
open Lean Parser
unsafe def zzgrf11 : Parser := symbol "zzirf11"
def zzbrf11 : Parser := "zzjrf11 " >> zzgrf11
syntax "zzkrf11 " zzbrf11 : term
end
example (zzkrf11 : Nat) : Nat := zzkrf11
