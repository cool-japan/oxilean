-- `do` programs in IO: let, let mut, reassignment, for, if, return, try/catch.

def sumTo (n : Nat) : IO Nat := do
  let mut acc := 0
  for i in [0:n+1] do
    acc := acc + i
  return acc

def classify (n : Nat) : IO String := do
  if n == 0 then
    return "zero"
  let half := n / 2
  if half * 2 == n then
    pure "even"
  else
    pure "odd"

def safeDiv (a b : Nat) : IO Nat := do
  try
    if b == 0 then
      throw (IO.userError "division by zero")
    return a / b
  catch e =>
    IO.eprintln s!"caught: {e}"
    return 0

def main : IO Unit := do
  let s ← sumTo 10
  IO.println s!"sum = {s}"
  let c ← classify 7
  IO.println c
  let q ← safeDiv 7 0
  IO.println q
