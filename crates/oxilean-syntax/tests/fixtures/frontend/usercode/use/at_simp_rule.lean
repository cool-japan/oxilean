import Lean
open Lean Elab Command

syntax (name := mycmd) "my_cmd_kw" : command

-- a template rule for the toolchain attribute kind `Lean.Parser.Attr.simp`
set_option hygiene false in
macro_rules | `(attr| simp) => `(attr| command_elab mycmd)

@[simp] def elabMy : CommandElab := fun _ => do
  logInfo "user elaborator ran"
  elabCommand (← `(syntax "zzqq" : term))

my_cmd_kw
#check zzqq
