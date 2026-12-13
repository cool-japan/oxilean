import Lean
open Lean

def userRhs (x y : TSyntax `term) : MacroM (TSyntax `term) :=
  dbgTrace "USER CODE: binder_predicate right side ran" fun _ => `($x > $y)

-- control first: a plain template right side, no user function (known)
binder_predicate x " >>>> " y:term => `($x > $y)

#check ∃ x >>>> 3, x = 4

-- the right side is Lean code (a call of a user function): Lean runs it at each use
binder_predicate x " >>> " y:term => userRhs x y

#check ∃ x >>> 3, x = 4
