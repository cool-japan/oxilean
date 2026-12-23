-- Step S4v, eighth run: a LOCAL rule on an application rewrites the body of `u` (a `let rec`).
def idd (n : Nat) : Nat := n
def go : Nat := 5
def u0 : Nat := idd 1
local macro_rules | `(idd $x:ident) => `(let rec $x:ident : Nat → Nat := fun n => n; $x 1)
def u : Nat := idd go
