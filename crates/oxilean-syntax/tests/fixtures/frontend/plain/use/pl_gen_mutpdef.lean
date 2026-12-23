-- Eighth run: the body of a definition of a `mutual` block is read in the namespace of the block:
-- `zzq` of `def A.p` is the root `zzq`, not `A.zzq` (the block has the atomic name `r`).
import Lean
open Lean Parser
def A.zzq : Parser := symbol "zzinner"
def zzq : Parser := symbol "zzouter"
mutual
@[term_parser] def A.p : Parser := leading_parser zzq
def r : Nat := 0
end
example (zzinner : Nat) : Nat := zzinner
example (zzouter : Nat) : Nat := zzouter
