import Lean
section
open Lean Parser
unsafe def zzbrf8.w : Nat := 7
@[term_parser] def zzbrf8 : Parser := leading_parser:zzbrf8.w "zzkrf8 " >> ident
end
example (zzkrf8 : Nat) : Nat := zzkrf8
