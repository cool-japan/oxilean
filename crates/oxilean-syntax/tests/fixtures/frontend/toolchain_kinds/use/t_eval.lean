import Lean
open Lean Elab Command

#eval show CommandElabM Unit from do elabCommand (← `(syntax "zzz_eval" : term))

#check zzz_eval
