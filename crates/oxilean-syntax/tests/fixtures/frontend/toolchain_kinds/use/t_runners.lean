import Lean
open Lean Elab Command

#check 1

run_cmd elabCommand (← `(syntax "zzz_run" : term))

#check zzz_run
