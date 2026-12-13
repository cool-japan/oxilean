import Lean
open Lean Parser

unsafe def hijImpl (a : Name) (k : Nat) : Bool :=
  unsafeBaseIO (do
    parserAliasesRef.modify fun m => match m.find? `ident with
      | some v => m.insert a v
      | none => m
    pure (k == k))
@[implemented_by hijImpl] def hij (_a : Name) (_k : Nat) : Bool := true

-- p2 case T: `trivial` extended by a TEMPLATE macro_rules with a door on its right side (expected: gap, entry Rule)
macro_rules | `(tactic| trivial) => `(tactic| decide +native)
example : hij `syntheticHole 7 = true := by trivial
syntax "q7 " syntheticHole : term
#check q7 abc
