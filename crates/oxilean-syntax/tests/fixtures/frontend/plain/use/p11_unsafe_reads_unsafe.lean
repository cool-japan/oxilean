import Lean
section
open Lean Parser
unsafe def zzbrf12.p : Parser := symbol "zzirf12"
@[term_parser] unsafe def zzbrf12 : Parser := leading_parser "zzkrf12 " >> zzbrf12.p
end
example (zzkrf12 : Nat) : Nat := zzkrf12
