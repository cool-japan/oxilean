import Lean
open Lean Elab
macro "zzin" : attr => `(attr| inline)
syntax (name := X.simp) "zzat " ident : attr
macro_rules (kind := X.simp) | `(attr| zzat $_k) => `(attr| noinline)
namespace Q
scoped macro_rules (kind := X.simp) | `(attr| zzat $_k) => `(attr| inline)
end Q
example (zzin : Nat) : Nat := zzin
syntax (name := zzT) "zzt" : term
@[inline] def zza (n : Nat) : Nat := n
macro_rules | `(zzt) => `(zza 3)
macro_rules (kind := zzT) | `(zzt) => `(4)
@[simp] theorem zzb : zza 1 = 1 := rfl
example : Nat := zzt
macro "zztac" : tactic => `(tactic| exact zzt)
@[noinline] def zzc : Nat := by zztac
notation "zznot" => zza 5
example (zznot : Nat) : Nat := zznot
example (zzt : Nat) : Nat := zzt
