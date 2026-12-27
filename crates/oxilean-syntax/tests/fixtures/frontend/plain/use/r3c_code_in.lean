-- S4w part 3c: a kind of the file whose macro is CODE (`@[macro zza]`), with a newer rule from an earlier part of
-- the command. Lean tries the newer rule first: a definition, `zzold` is no token.
import Lean
open Lean Syntax
macro (name := zzb) "zzcmdb" : command => `(notation "zzold" => 5)
syntax (name := zza) "zzcmda" : command
@[macro zza] def zzSetKind : Macro := fun s => pure (setKind s `zzb)
macro_rules | `(zzcmda) => `(def zzdummy := 1) in
zzcmda
example (zzold : Nat) : Nat := zzold
