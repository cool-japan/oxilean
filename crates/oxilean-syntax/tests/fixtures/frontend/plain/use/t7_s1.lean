import Lean
open Lean Elab
syntax (name := zzK) "zzk" : command
syntax (name := X.simp) "zzat " ident : attr
def zzG : Macro := fun _ => `(notation "zzold" => 0)
namespace Q
scoped macro_rules (kind := X.simp) | `(attr| zzat $k) => `(attr| macro $k)
end Q
macro "zzmk " k:ident : term => `(let rec @[zzat $k] zzF : Macro := zzG; 1)
open Q
def zzuse : Nat := zzmk zzK
zzk
example (zzold : Nat) : Nat := zzold
