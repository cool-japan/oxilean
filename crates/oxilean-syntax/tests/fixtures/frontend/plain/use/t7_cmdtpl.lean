import Lean
open Lean Elab
syntax (name := zzK) "zzk" : command
syntax (name := X.simp) "zzat " ident : attr
def zzG : Macro := fun _ => `(notation "zzold" => 0)
macro "zzmk " k:ident : term => `(let rec @[zzat $k] zzF : Macro := zzG; 1)
set_option hygiene false in
macro "zzgen" : command => `(macro_rules (kind := X.simp) | `(attr| zzat $$k) => `(attr| macro $$k))
zzgen
def zzuse : Nat := zzmk zzK
zzk
example (zzold : Nat) : Nat := zzold
