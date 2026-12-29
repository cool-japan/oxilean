import Lean
section
open Lean Parser
def zzbrf1.eq_1 : Parser := symbol "zzirf1"
@[term_parser] def zzbrf1 : Parser := leading_parser "zzkrf1 " >> zzbrf1.eq_1
end
example (zzkrf1 : Nat) : Nat := zzkrf1
