import Lean
open Lean Elab
syntax (name := zzK) "zzk" : command
syntax (name := X.simp) "zzat " ident : attr
def zzG : Macro := fun _ => `(notation "zzold" => 0)
namespace Q
scoped macro_rules (kind := X.simp) | `(attr| zzat $k) => `(attr| macro $k)
end Q
def zzd (_h : Nat := by exact (let rec @[zzat zzK] zzF : Macro := zzG; 1)) : Nat := 1
open Q
def zzuse : Nat := zzd
zzk
example (zzold : Nat) : Nat := zzold
