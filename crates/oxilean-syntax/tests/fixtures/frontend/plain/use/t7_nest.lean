import Lean
open Lean Elab
syntax (name := zzK) "zzk" : command
syntax (name := X.simp) "zzat " attr : attr
def zzG : Macro := fun _ => `(notation "zzold" => 0)
macro "zzmk " k:ident : term => `(let rec @[zzat macro $k] zzF : Macro := zzG; 1)
macro_rules (kind := X.simp) | `(attr| zzat $a) => `(attr| $a)
def zzuse : Nat := zzmk zzK
zzk
example (zzold : Nat) : Nat := zzold
