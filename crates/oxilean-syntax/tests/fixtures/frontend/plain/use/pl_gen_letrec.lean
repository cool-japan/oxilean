-- W11 S4t (group R3, the narrowing of rule (a)): a `let rec` declares `g.Loop` in Lean's
-- environment (an uppercase name only the text gives); `syntax (name := g.Loop)` is refused.
def g (n : Nat) : Nat :=
  let rec Loop : Nat → Nat
    | 0 => 0
    | k + 1 => Loop k
  Loop n
syntax (name := g.Loop) "zzloop" : term
#check zzloop
