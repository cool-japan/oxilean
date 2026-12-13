import Uc.AttrRule
open Lean Elab Command
-- S4l entry 1: the rule of `Uc.AttrRule` turns `@[simp]` into `command_elab mycmdR` here.
@[simp] def elabMyR : CommandElab := fun _ => do
  logInfo "user elaborator ran"
  elabCommand (← `(syntax "zzqqR" : term))
my_cmd_kwR
#check zzqqR
