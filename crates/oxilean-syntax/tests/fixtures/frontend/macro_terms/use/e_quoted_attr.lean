open Lean in
macro "w11qa" : command => do
  let k := mkIdent `Lean.Parser.Command.check
  `(attribute [local command_elab $k] Lean.Elab.Command.elabCheck)
#check Nat
syntax "w11qa2" : term
#check w11qa2
