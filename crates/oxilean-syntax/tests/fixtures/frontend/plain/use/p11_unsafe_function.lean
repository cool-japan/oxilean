import Lean
section
open Lean Parser
unsafe def zzgrf29 (s : String) : Parser := symbol s
@[term_parser] def zzbrf29 : Parser := leading_parser "zzkrf29 " >> zzgrf29 "zzirf29"
end
example (zzkrf29 : Nat) : Nat := zzkrf29
