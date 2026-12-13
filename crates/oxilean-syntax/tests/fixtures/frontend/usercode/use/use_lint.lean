import Uc.M
/-! T3 probe: a linter that changes the environment (restored by runLinters?) and a process-wide
alias value (not restored?). -/
open Lean Elab Command Parser
def uctkLint := 1
syntax "ucn0 " num : term
#check ucn0 abc
#print "uc_go"
#check uctkLint
syntax "ucn1 " num : term
#check ucn1 abc
#check ucn1 3
run_cmd do
  let s := parserExtension.getState (← getEnv)
  logInfo m!"token uctkLint in env: {(s.tokens.find? "uctkLint").isSome}"
