import Lean
-- S4s D1: maxSynthPendingDepth 0 (below Lean's default 1): a pending instance problem at depth 1 is refused
set_option maxSynthPendingDepth 0
open Lean Parser
@[term_parser] def pZ : Parser := leading_parser "zzpz " >> ident
#check zzpz x
syntax "zzsz" : term
