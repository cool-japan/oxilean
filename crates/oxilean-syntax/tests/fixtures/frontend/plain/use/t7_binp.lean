import Lean
open Lean Elab
syntax (name := zzK) "zzk" : command
syntax (name := X.simp) "zzat " ident : attr
def zzG : Macro := fun _ => `(notation "zzold" => 0)
set_option hygiene false in
binder_predicate x " zzbp" => `((let rec @[zzat zzK] zzF : Macro := zzG; $x = 1))
macro_rules (kind := X.simp) | `(attr| zzat $k) => `(attr| macro $k)
def zzuse : Prop := ∃ x zzbp, x = 1
zzk
example (zzold : Nat) : Nat := zzold
