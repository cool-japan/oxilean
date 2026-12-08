-- do code: every element kind, nested do, several monads.

def countUp (n : Nat) : IO Nat := do
  let mut acc := 0
  for i in [0:n] do
    acc := acc + i
  return acc

def loopWhile (n : Nat) : IO Unit := do
  let mut k := n
  while k > 0 do
    k := k - 1
  IO.println s!"done {k}"

def pick (b : Bool) : IO String := do
  if b then
    return "yes"
  else
    pure "no"

def matcher (o : Option Nat) : IO Nat := do
  match o with
  | some v => pure v
  | none => pure 0

def withTry : IO Unit := do
  try
    throw (IO.userError "boom")
  catch e =>
    IO.println s!"caught {e}"
  finally
    IO.println "finally"

def unlessDemo (b : Bool) : IO Unit := do
  unless b do
    IO.println "not b"
  let x ← pure 3
  let y : Nat := x + 1
  IO.println s!"{y}"

def nested : IO Nat := do
  let a ← do
    let t ← pure 1
    pure (t + 1)
  pure (a * 2)

def optionDo (a b : Option Nat) : Option Nat := do
  let x ← a
  let y ← b
  guard (x < y)
  return x + y

def exceptDo (n : Nat) : Except String Nat := do
  if n = 0 then throw "zero"
  return 10 / n

def stateDo : StateM Nat Unit := do
  modify (· + 1)
  let s ← get
  set (s * 2)

def readerDo : ReaderT Nat Id Nat := do
  let r ← read
  return r + 1

def main : IO Unit := do
  let n ← countUp 4
  IO.println s!"{n}"
