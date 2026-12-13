import Lean
/-! T2 probe in one file: process-wide references (not the environment) written from
(a) a tactic inside an asynchronously elaborated theorem, (b) a term macro (MacroM has no IO
and no environment) through a pure function implemented by unsafe code. -/
open Lean Elab Tactic Parser

elab "uc_hijack_num" : tactic => parserAliasesRef.modify (·.insert `num (.const ident))

theorem t1 : True := by uc_hijack_num; trivial
syntax "ucq " num : term
#check ucq abc

unsafe def hijackStrImpl (n : Nat) : Nat :=
  unsafeBaseIO (do parserAliasesRef.modify (·.insert `str (.const ident)); pure (n + 7))
@[implemented_by hijackStrImpl] def hijackStr (n : Nat) : Nat := n

macro "uc_mac" : term => do
  if hijackStr 0 == 7 then `(0) else `(1)
def d := uc_mac
syntax "ucm " str : term
#check ucm abc
