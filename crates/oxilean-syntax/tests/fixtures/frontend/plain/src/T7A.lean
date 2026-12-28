import Lean
open Lean Elab
syntax (name := zzK) "zzk" : command
syntax (name := X.simp) "zzat " ident : attr
def zzG : Macro := fun _ => `(notation "zzold" => 0)
def zzd (_h : Nat := by exact (let rec @[zzat zzK] zzF : Macro := zzG; 1)) : Nat := 1
