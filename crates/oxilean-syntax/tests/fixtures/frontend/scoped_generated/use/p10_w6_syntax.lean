import Lean
macro "zzmk" : command => `(with_weak_namespace zzW syntax (name := zzK) "zzk56" : term)
macro "zzmj" : command => `(with_weak_namespace zzW syntax (name := zzK) "zzk57" : term)
zzmk
zzmj
example (zzk56 : Nat) : Nat := zzk56
example (zzk57 : Nat) : Nat := zzk57
