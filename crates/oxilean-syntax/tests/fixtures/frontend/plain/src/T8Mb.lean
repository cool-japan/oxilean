import Lean
open Lean Elab
syntax (name := zzK) "zzk" : command
def zzG : Macro := fun _ => `(notation "zzold" => 0)
syntax (name := X.simp) "zzt " attr : attr
macro "zzmk " k:ident : term => `(let rec @[zzt macro $k] zzF : Macro := zzG; 1)
