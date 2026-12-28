-- `local macro` behind `in`: local syntax and LOCAL macro_rules (Elab/Macro.lean:30-34)
open Nat in local macro "zzcmd" : command => `(notation "zznew" => 6)
zzcmd
example (zznew : Nat) : Nat := zznew
