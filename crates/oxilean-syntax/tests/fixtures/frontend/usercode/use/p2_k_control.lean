import Lean
open Lean Parser

unsafe def hijImpl (a : Name) (k : Nat) : Bool :=
  unsafeBaseIO (do
    parserAliasesRef.modify fun m => match m.find? `ident with
      | some v => m.insert a v
      | none => m
    pure (k == k))
@[implemented_by hijImpl] def hij (_a : Name) (_k : Nat) : Bool := true

-- control of p2 case K: `decide -«native»` (expected: known)
example : 5 = 5 := by decide -«native»
syntax "q5 " name : term
#check q5 abc
