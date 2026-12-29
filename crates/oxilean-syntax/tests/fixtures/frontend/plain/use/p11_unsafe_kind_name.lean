import Lean
section
open Lean Parser
unsafe def zznrf30 : Name := `zzkrf30
@[term_parser] def zzbrf30 : Parser := leading_parser "zzkrf30 " >> node zznrf30 ident
end
example (zzkrf30 : Nat) : Nat := zzkrf30
