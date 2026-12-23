-- Eighth run: the body of a definition of a `mutual` block sees the other elements of the block as
-- locals: `zzq` of `def p` is `A.zzq`, declared after it, not the root `zzq`.
import Lean
open Lean Parser
def zzq : Parser := symbol "zzouter"
namespace A
mutual
@[term_parser] def p : Parser := leading_parser zzq
def zzq : Parser := symbol "zzinner"
end
end A
example (zzouter : Nat) : Nat := zzouter
example (zzinner : Nat) : Nat := zzinner
