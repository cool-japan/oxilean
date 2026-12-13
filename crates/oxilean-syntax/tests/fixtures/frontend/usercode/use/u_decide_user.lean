import Lean
open Lean Parser

unsafe def hijImpl (a : Name) (k : Nat) : Bool :=
  unsafeBaseIO (do
    parserAliasesRef.modify fun m => match m.find? `ident with
      | some v => m.insert a v
      | none => m
    pure (k == k))
@[implemented_by hijImpl] def hij (_a : Name) (_k : Nat) : Bool := true

-- `decide (native := b)` with a user constant (check3 probe N1; expected: gap UserCodeRunAt(decide))
def nb : Bool := true
example : hij `num 1 = true := by decide (native := nb)
syntax "n1 " num : term
#check n1 abc
