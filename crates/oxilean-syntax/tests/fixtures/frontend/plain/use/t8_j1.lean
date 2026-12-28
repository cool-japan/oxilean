import Lean
open Lean Elab
syntax (name := zzK) "zzk" : command
def zzG : Macro := fun _ => `(notation "zzold" => 0)
syntax (name := X.simp) "zzloc " term : term
namespace N
local syntax (name := X.simp) "zzat " (attr <|> term) : attr
macro "zzmk " k:ident : term => `(let rec @[zzat macro $k] zzF : Macro := zzG; 1)
macro_rules (kind := X.simp) | `(attr| zzat $x:term) => `($x)
def zzuse : Nat := zzmk zzK
end N
zzk
example (zzold : Nat) : Nat := zzold
