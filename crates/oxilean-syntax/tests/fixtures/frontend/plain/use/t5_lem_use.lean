import T5Lem
@[simp] lemma zza (n : Nat) : n + 0 = n := by
  first | rfl
        | simp
open Nat in
/-- doc -/
lemma zzb : succ 1 = 2 := rfl
lemma ZzN.zzc {n : Nat} (h : n = 1) : 1 = n :=
  h.symm
notation "zzold" => 5
example (zzold : Nat) : Nat := zzold
