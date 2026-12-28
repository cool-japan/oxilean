import Lean
open Lean Elab
syntax (name := zzK) "zzk" : command
syntax (name := X.simp) "zzat " ident : attr
def zzG : Macro := fun _ => `(notation "zzold" => 0)
macro "zzmk " k:ident : term => `(let rec @[zzat $k] zzF : Macro := zzG; 1)
section
local macro_rules (kind := X.simp) | `(attr| zzat $k) => `(attr| macro $k)
def zzuse : Nat := zzmk zzK
end
zzk
example (zzold : Nat) : Nat := zzold
