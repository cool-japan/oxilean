import Lean
open Lean Elab Command
-- `local elab` behind `in`: local syntax and GLOBAL elab_rules (Elab/ElabRules.lean elabElab)
open Nat in local elab "zzcmd" : command => do elabCommand (← `(notation "zznew" => 6))
zzcmd
example (zznew : Nat) : Nat := zznew
