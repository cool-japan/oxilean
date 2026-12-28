open Lean
macro (name := zzb) "zzcmdb" : command => `(notation "zzold" => 5)
mutual
open Nat
def zzd : Nat := 1
def zze : Nat := 1
end
zzcmdb
example (zzold : Nat) : Nat := zzold
