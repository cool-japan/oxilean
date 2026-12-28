import Lean
open Lean Elab
macro "zzin" : attr => `(attr| inline)
@[zzin] def zza (n : Nat) : Nat := n
example (zzin : Nat) : Nat := zzin
