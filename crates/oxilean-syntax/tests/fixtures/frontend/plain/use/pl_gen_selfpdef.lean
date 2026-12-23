-- Eighth run: the body of a definition sees the definition itself as a local: `zzq` of
-- `def A.zzq` is `A.zzq` (a recursion Lean refuses), not the root `zzq`.
import Lean
open Lean Parser
def zzq : Parser := symbol "zzouter"
#guard_msgs (drop error) in
@[term_parser] def A.zzq : Parser := leading_parser zzq
example (zzouter : Nat) : Nat := zzouter
