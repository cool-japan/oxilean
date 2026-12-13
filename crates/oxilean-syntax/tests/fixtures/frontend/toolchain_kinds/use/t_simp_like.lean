import Lean

declare_simp_like_tactic mySimpTac "my_simp_tac "

example : True ∧ True := by my_simp_tac
