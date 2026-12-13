import Lean
open Lean Parser

unsafe def hijImpl (a : Name) (k : Nat) : Bool :=
  unsafeBaseIO (do
    parserAliasesRef.modify fun m => match m.find? `ident with
      | some v => m.insert a v
      | none => m
    pure (k == k))
@[implemented_by hijImpl] def hij (_a : Name) (_k : Nat) : Bool := true

-- control of p2 case T (expected: known)
macro_rules | `(tactic| trivial) => `(tactic| decide)
example : 1 = 1 := by trivial
syntax "q7 " syntheticHole : term
#check q7 abc
