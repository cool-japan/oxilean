import R9Q
open Lean
macro (name := zzc) "zzcmdc" : command => `(notation "zznew" => 6)
open ZzN
@[macro zzq] def zzSetC : Macro := fun s => pure (Syntax.setKind s `zzc)
zzcmdq
example (zzold : Nat) : Nat := zzold
example (zznew : Nat) : Nat := zznew
