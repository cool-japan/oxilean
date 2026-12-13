import Lean
open Lean Parser

unsafe def hijImpl (a : Name) (k : Nat) : Bool :=
  unsafeBaseIO (do
    parserAliasesRef.modify fun m => match m.find? `ident with
      | some v => m.insert a v
      | none => m
    pure (k == k))
@[implemented_by hijImpl] def hij (_a : Name) (_k : Nat) : Bool := true

-- control of p2 case G: the same rule with a right side without a door (expected: known)
def arrG : Array Nat := if hij `hole 6 then #[1, 2, 3] else #[]
macro_rules | `(tactic| get_elem_tactic_extensible) => `(tactic| decide)
def useG : Nat := arrG[1]
syntax "q6 " hole : term
#check q6 abc
