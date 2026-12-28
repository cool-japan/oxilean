-- fix turn 1, F-2 (b): the rule of a `local elab` reached by a macro whose template made the node here
import Lean
open Lean Elab Command
local elab "zzlecmd" : command => do elabCommand (← `(notation "zznew" => 6))
macro "zzmk" : command => `(zzlecmd)
