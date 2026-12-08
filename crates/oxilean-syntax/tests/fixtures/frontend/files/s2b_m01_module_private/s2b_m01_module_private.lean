module
import Lean
syntax "mq1" : term
def a1 := mq1
local syntax "mq2" : term
def a2 := mq2
syntax "mq3" Lean.Parser.Tactic.tacticSeq : term
def a3 := mq3 rfl
syntax "mq4" : tactic
example : True := by mq4
notation "mq5" => 5
def a5 := mq5
local notation "mq6" => 6
def a6 := mq6
macro "mq7" : term => `(7)
def a7 := mq7
declare_syntax_cat mcat
syntax "mq8" : mcat
syntax "mq9" mcat : term
def a9 := mq9 mq8
