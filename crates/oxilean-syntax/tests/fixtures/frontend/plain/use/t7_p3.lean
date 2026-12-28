import Lean
open Lean Elab Parser
def zzd (_h : Nat := by exact (let rec @[term_parser] zzp : Parser := leadingNode `zzq maxPrec "zzold"; 1)) : Nat := 1
def zzuse : Nat := zzd
example (zzold : Nat) : Nat := zzold
