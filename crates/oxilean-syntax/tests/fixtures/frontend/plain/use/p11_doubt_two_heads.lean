import Lean
section
open Lean Parser
def Adb1.zzbdb1.alts (s : String) : Parser := symbol s
def Bdb1.zzbdb1.alts (s : String) : String := s
open Adb1 Bdb1 in
@[term_parser] def zzbdb1 : Parser := leading_parser "zzkdb1 " >> zzbdb1.alts "zzidb1"
end
example (zzkdb1 : Nat) : Nat := zzkdb1
