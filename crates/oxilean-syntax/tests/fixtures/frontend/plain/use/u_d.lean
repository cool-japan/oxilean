import R9Q
open Lean
macro (name := zzc) "zzcmdc" : command => `(notation "zznew" => 6)
@[macro zzq] def zzSetC : Macro := fun s => pure (Syntax.setKind s `zzc)
open ZzN
zzcmdq
example (zzold : Nat) : Nat := zzold
example (zznew : Nat) : Nat := zznew
