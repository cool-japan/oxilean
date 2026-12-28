import T7Rt
open Lean
def zzG : Macro := fun _ => `(notation "zzold" => 0)
macro "zzmk " k:ident : term => `(let rec @[zzat $k] zzF : Macro := zzG; 1)
