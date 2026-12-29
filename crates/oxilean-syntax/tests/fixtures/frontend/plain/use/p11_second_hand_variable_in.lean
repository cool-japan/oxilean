import Lean
syntax zzsv1 := "zzinv1"
variable (zzsv1 : Nat) in
syntax "zzkv1 " zzsv1 : term
example (zzkv1 : Nat) : Nat := zzkv1
