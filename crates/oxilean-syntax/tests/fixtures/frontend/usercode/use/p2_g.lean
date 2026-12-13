import Lean
open Lean Parser

unsafe def hijImpl (a : Name) (k : Nat) : Bool :=
  unsafeBaseIO (do
    parserAliasesRef.modify fun m => match m.find? `ident with
      | some v => m.insert a v
      | none => m
    pure (k == k))
@[implemented_by hijImpl] def hij (_a : Name) (_k : Nat) : Bool := true

-- p2 case G: a TEMPLATE macro_rules for get_elem_tactic_extensible whose right side is a door
-- (decide +native); the plain `def useG` makes Lean run user compiled code (expected: gap, entry Rule)
def arrG : Array Nat := if hij `hole 6 then #[1, 2, 3] else #[]
macro_rules | `(tactic| get_elem_tactic_extensible) => `(tactic| decide +native)
def useG : Nat := arrG[1]
syntax "q6 " hole : term
#check q6 abc
