import Lean
open Lean
-- the same term at one position under two precedences (application argument and top level)
def k1 := Nat.succ (1 + 2) + Nat.succ 1 + 2
def k2 (f : Nat → Nat) := f (f (f 1)) + f 1 * f 2
-- two quotation depths
def k3 (x : Term) : MacroM Term := `(`($x + $$x))
def k4 (x : Term) : MacroM Term := `($x + `($x))
-- forbidden tokens: `do` and `then` regions
def k5 (b : Bool) : IO Unit := do if b then pure () else pure ()
def k6 (xs : List Nat) : Id Nat := do
  for x in xs.map fun y => y + 1 do
    pure ()
  return 0
def k7 (n : Nat) := match n with | 0 => fun x => x | _ => fun x => x + 1
def k8 (b : Bool) := if b then fun x : Nat => x else fun x => x
-- open … in around the same text (token tables)
namespace TokNS
scoped syntax "tok?" : term
end TokNS
syntax "tok" : term
def k9 := 1
open TokNS in def k10 := tok?
def k11 := tok?
open TokNS in def k12 := tok?
def k13 := tok?
-- position checks: colGt inside tactic blocks at several columns
theorem k14 : True ∧ True := by
  constructor
  · trivial
  · trivial
theorem k15 : True ∧ True := by
    constructor
    all_goals
      trivial
def k16 := Nat.succ
  1
def k17 := (Nat.succ
1)
def k18 : Nat :=
  let x := 1
  x
def k19 := fun x =>
  x + 1
-- the same text in term and pattern position
def k20 (n : Nat) := match n + 1, n with | a, b => a + b
def k21 := [1, 2, 3].foldl (fun a b => a + b) 0 + [1, 2, 3].foldl (· + ·) 0
