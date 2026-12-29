import Lean
section
open Lean Parser
@[term_parser] def zzru1.{u} : Parser := leading_parser "zzkru1 " >> ident
end
example (zzkru1 : Nat) : Nat := zzkru1
