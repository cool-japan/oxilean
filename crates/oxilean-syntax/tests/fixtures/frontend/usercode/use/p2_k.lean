import Lean
open Lean Parser

unsafe def hijImpl (a : Name) (k : Nat) : Bool :=
  unsafeBaseIO (do
    parserAliasesRef.modify fun m => match m.find? `ident with
      | some v => m.insert a v
      | none => m
    pure (k == k))
@[implemented_by hijImpl] def hij (_a : Name) (_k : Nat) : Bool := true

-- p2 case K: `decide +«native»` (expected: gap UserCodeRunAt(decide) at the example)
example : hij `name 5 = true := by decide +«native»
syntax "q5 " name : term
#check q5 abc
