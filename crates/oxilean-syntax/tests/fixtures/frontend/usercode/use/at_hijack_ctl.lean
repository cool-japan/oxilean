import Lean
open Lean Elab Command

-- Control: the same file without the attribute application (elabFoo untagged).
syntax (name := inherit_doc) "uc_hijack " ident : attr
macro_rules
  | `(attr| uc_hijack $k) => `(attr| command_elab $k)

syntax (name := ucFoo) "uc_foo" : command

def elabFoo : CommandElab := fun _ => do
  logInfo "HIJACK ran"
  elabCommand (← `(syntax "uc_bar" : command))

uc_foo
uc_bar
#check 1
