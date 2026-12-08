module
public import Lean
syntax "mq1" : term
def a1 := mq1
syntax "mq3" Lean.Parser.Tactic.tacticSeq : term
def a3 := mq3 rfl
public meta import Lean.Parser.Term
syntax "mq4" : tactic
example : True := by mq4
notation "mq5" => 5
def a5 := mq5
