import Lean
-- check7/probes/p7a.lean case 4: tactic_alt (an attrnot row since door round six) writes data only (known)
syntax (name := myTac) "my_tac" : tactic
@[tactic_alt myTac] syntax (name := myTac2) "my_tac2" : tactic
@[tactic_alt Lean.Parser.Tactic.intro] def g4 : Nat := 0
#check g4
