-- template-only notation and macro (expected: known, Lean's trees)
notation "‖" x "‖" => x + 1
infixl:65 " +++ " => Nat.add
macro "twice! " x:term : term => `($x + $x)
macro_rules | `(tactic| trivial) => `(tactic| rfl)
example : ‖1‖ = 2 := rfl
example : twice! 1 = 2 := rfl
syntax "u " num : term
#check 1
