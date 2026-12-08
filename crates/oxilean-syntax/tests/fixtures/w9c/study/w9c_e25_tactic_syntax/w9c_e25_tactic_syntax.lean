syntax "mytac" : tactic
macro_rules | `(tactic| mytac) => `(tactic| trivial)
syntax "mytac2 " colGt term : tactic
macro_rules | `(tactic| mytac2 $t) => `(tactic| exact $t)
syntax "mytac3 " (num),* : tactic
macro_rules | `(tactic| mytac3 $_,*) => `(tactic| trivial)
theorem tt1 : True := by mytac
theorem tt2 : True := by
  mytac2 trivial
theorem tt3 : True := by
  mytac2
    trivial
theorem tt4 : True := by
  mytac2
  trivial
theorem tt5 : True := by mytac3 1, 2, 3
theorem tt6 : True := by
  mytac <;> mytac
theorem tt7 : True ∧ True := by
  constructor
  all_goals mytac
syntax "mytac4" tacticSeq : tactic
macro_rules | `(tactic| mytac4 $s) => `(tactic| ($s))
theorem tt8 : True := by
  mytac4
    trivial
theorem tt9 : True := by
  mytac4 trivial
declare_syntax_cat w9conv
syntax "w9c" : w9conv
syntax "convw9 " w9conv : tactic
macro_rules | `(tactic| convw9 w9c) => `(tactic| trivial)
theorem tt10 : True := by convw9 w9c
theorem tt11 (n : Nat) : n = n := by
  cases n
  · rfl
  · rfl
theorem tt12 : True := by
  first
    | mytac
    | trivial
theorem tt13 : True := by
  (mytac)
theorem tt14 : True := by
  · mytac
theorem tt15 : 1 = 1 ∧ 2 = 2 := by
  refine ⟨?a, ?b⟩
  case a => rfl
  case b => rfl
theorem tt16 : True := by
  have : True := by mytac
  exact this
theorem tt17 : True := by
  suffices h : True by exact h
  trivial
theorem tt18 : True := by
  show True; trivial
theorem tt19 (h : 1 = 1) : True := by
  revert h
  intro
  trivial
theorem tt20 : True := by
  exact by
    exact by trivial
