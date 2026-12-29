import Lean
section
open Lean Parser
def Adb2.zzbdb2.alts (s : String) : Parser := symbol s
def Bdb2.zzbdb2.alts (s : String) : String := s
open Adb2 Bdb2 in
def zzbdb2 := zzbdb2.alts "zzidb2"
syntax "zzkdb2 " zzbdb2 : term
end
example (zzkdb2 : Nat) : Nat := zzkdb2
