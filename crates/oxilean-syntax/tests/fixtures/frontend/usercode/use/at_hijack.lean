import Lean
open Lean Elab Command

-- A user attribute syntax whose node kind ends in `inherit_doc` (an N row of the door table),
-- expanded by a template macro into the R attribute `command_elab`.
syntax (name := inherit_doc) "uc_hijack " ident : attr
macro_rules
  | `(attr| uc_hijack $k) => `(attr| command_elab $k)

syntax (name := ucFoo) "uc_foo" : command

@[uc_hijack ucFoo] def elabFoo : CommandElab := fun _ => do
  logInfo "HIJACK ran"
  elabCommand (← `(syntax "uc_bar" : command))

uc_foo
uc_bar
#check 1
