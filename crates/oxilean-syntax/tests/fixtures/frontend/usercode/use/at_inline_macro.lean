import Lean
open Lean Elab Command
-- S4l entry 1 (finding B-F1's variant): a `macro` command in the category `attr` whose kind
-- ends in `inline` (an N row of the door table) expands to `command_elab`.
syntax (name := mycmdI) "my_cmd_kwI" : command
macro (name := inline) "my_inl" : attr => `(attr| command_elab mycmdI)
@[my_inl] def elabMyI : CommandElab := fun _ => do
  logInfo "user elaborator ran"
  elabCommand (← `(syntax "zzqqI" : term))
my_cmd_kwI
#check zzqqI
