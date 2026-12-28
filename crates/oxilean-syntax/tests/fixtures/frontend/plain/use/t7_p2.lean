import Lean
open Lean Elab Parser
macro "zzmk" : term => `(let rec @[term_parser] zzp : Parser := leadingNode `zzq maxPrec "zzold"; 1)
def zzuse : Nat := zzmk
example (zzold : Nat) : Nat := zzold
