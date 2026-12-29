import Lean
section
open Lean Parser
unsafe def zzsrf10 : String := "zzkrf10 "
@[term_parser] def zzbrf10 : Parser := leading_parser symbol zzsrf10 >> ident
end
example (zzkrf10 : Nat) : Nat := zzkrf10
