-- W11 S4t entry 2 (finding A-F3 of the check of S4s): a module whose ONLY user code is the
-- registration of a deriving handler; the handler elaborates a `syntax`.
import Lean
open Lean Elab Command
class HC (α : Type) : Prop where
initialize registerDerivingHandler ``HC fun _ => do
  elabCommand (← `(syntax "tkH" : term))
  return true
