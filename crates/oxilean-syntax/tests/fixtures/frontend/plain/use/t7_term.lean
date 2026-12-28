import Lean
open Lean Elab
syntax (name := zzK) "zzk" : command
syntax (name := X.simp) "zzat " ident : attr
def zzG : Macro := fun _ => `(notation "zzold" => 0)
syntax (name := X.macro) "zzm " ident : term
macro "zzmk " k:ident : term => `(let rec @[zzat $k] zzF : Macro := zzG; 1)
macro_rules (kind := X.simp) | `(attr| zzat $k) => `(zzm $k)
def zzuse : Nat := zzmk zzK
zzk
example (zzold : Nat) : Nat := zzold
