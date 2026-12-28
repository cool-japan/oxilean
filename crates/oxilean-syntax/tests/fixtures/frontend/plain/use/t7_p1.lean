import Lean
open Lean Elab Parser
def zzuse : Nat := let rec @[term_parser] zzp : Parser := leadingNode `zzq maxPrec "zzold"; 1
example (zzold : Nat) : Nat := zzold
