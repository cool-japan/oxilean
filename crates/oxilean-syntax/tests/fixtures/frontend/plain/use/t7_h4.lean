import Lean
open Lean Elab
syntax (name := zzK) "zzk" : command
syntax (name := X.simp) "zzat " ident : attr
def zzG : Macro := fun _ => `(notation "zzold" => 0)
syntax "zzmk " ident : term
macro_rules | `(zzmk $k:ident) => `(let rec @[zzat $k] zzF : Macro := zzG; 1)
macro_rules (kind := X.simp) | `(attr| zzat $k) => `(attr| macro $k)
def zzuse : Nat := zzmk zzK
zzk
example (zzold : Nat) : Nat := zzold
