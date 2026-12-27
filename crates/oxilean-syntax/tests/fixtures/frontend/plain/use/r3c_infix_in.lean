-- S4w part 3c (a form that was safe before): the same for `infixl` (a toolchain macro to `notation`).
macro_rules | `(infixl:65 " +++ " => Nat.add) => `(def zzdummy := 1) in
infixl:65 " +++ " => Nat.add
example (a b : Nat) : Nat := a +++ b
