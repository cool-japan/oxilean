import Lean
open Lean Elab
syntax (name := zzK) "zzk" : command
def zzG : Macro := fun _ => `(notation "zzold" => 0)
macro "zzmk" : term => `(let rec @[inline] zzF : Macro := zzG; 1)
set_option hygiene false in
macro_rules (kind := Lean.Parser.Attr.simple) | `(attr| inline) => `(attr| macro zzK)
def zzuse : Nat := zzmk
zzk
example (zzold : Nat) : Nat := zzold
