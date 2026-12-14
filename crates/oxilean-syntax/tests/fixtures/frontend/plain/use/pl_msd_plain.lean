import Lean
-- S4s D1: Mathlib's value of maxSynthPendingDepth with plain parser definitions, a syntax, a notation and a macro: every registration as at the default
set_option maxSynthPendingDepth 3
open Lean Parser
@[term_parser] def pM : Parser := leading_parser "zzpm " >> ident >> checkPrec 10 >> numLit
#check zzpm x 5
syntax "zzsm " term:max : term
notation "zznm" => (1 : Nat)
macro "zzmm" : term => `(2)
#check zznm
#check zzmm
