import Lean
section
open Lean Parser
theorem zzbrf15.eq_unfold : True := trivial
@[term_parser] def zzbrf15 : Parser := leading_parser "zzkrf15 " >> ident
end
example (zzkrf15 : Nat) : Nat := zzkrf15
