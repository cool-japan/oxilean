import Lean
open Lean
syntax (name := X.c) "zzat " ident : attr
namespace N
syntax X.c := "zzfoo"
macro_rules (kind := X.c) | `(attr| zzat $k) => `(command| macro "zzq" : command => `(def $k := 0))
end N
example (zzq : Nat) : Nat := zzq
@[zzat zzb] def zzu := 1
example (zzq : Nat) : Nat := zzq
