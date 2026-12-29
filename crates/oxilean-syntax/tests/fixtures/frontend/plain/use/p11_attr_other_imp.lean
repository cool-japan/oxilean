import Lean
import P11Const
open Lean
syntax (name := X.c) "zzat " ident : attr
namespace N
macro_rules (kind := X.c) | `(attr| zzat $k) => `(command| macro "zzq" : command => `(def $k := 0))
end N
example (zzq : Nat) : Nat := zzq
@[zzat zzb] def zzu := 1
example (zzq : Nat) : Nat := zzq
