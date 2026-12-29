import Lean
section
open Lean Parser
def zzbrf24.eq_2 : Parser := symbol "zzirf24"
def zzbrf24.induct : Parser := symbol "zzjrf24"
@[term_parser] def zzbrf24 : Parser := leading_parser "zzkrf24 " >> zzbrf24.eq_2 >> zzbrf24.induct
end
example (zzkrf24 : Nat) : Nat := zzkrf24
