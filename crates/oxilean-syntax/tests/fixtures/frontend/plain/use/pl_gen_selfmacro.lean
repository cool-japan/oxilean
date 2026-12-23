-- Eighth run: the body of a macro function sees the function itself as a local: `setKind` of
-- `def A.setKind` is `A.setKind`, so Lean refuses the definition and `zza` has no macro.
import Lean
open Lean Syntax
macro (name := zzb) "zzcmdb" : command => `(syntax "zzF" : term)
syntax (name := zza) "zzcmda" : command
#guard_msgs (drop error) in
@[macro zza] def A.setKind : Macro := fun s => pure (setKind s `zzb)
#guard_msgs (drop error) in
zzcmda
example (zzF : Nat) : Nat := zzF
