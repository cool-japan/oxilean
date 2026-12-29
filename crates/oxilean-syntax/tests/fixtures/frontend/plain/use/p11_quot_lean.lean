import Lean
notation (name := Zz.quot) "zzq " x:max => x
def zzf : Nat := zzq (with_decl_name% ZzN.zzd (let rec zzg (n : Nat) : Nat := n; zzg 1))
open ZzN.zzd (zzg)
def zzh : zzq ((h : Nat := by exact (let rec zzi (n : Nat) : Nat := n; zzi 1)) → Nat) := fun h => h
def zzuse : Nat := zzh
open zzuse (zzi)
example (zzold : Nat) : Nat := zzold
