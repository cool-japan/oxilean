-- `do` blocks by Lean's layout (round 3, S2-02): elements in the column of the first one,
-- arguments right of it, `;` between elements, `{ … }`; the elements OxiLean does not read
-- (`let mut`, `for`, `while`, `unless`, a reassignment, `return` alone, `try`, `let … | …`) are
-- named, and the declaration after each block is read.
def c3 (n : Nat) : Nat := Id.run do
  let x := n
  let y := x
  pure y

def sumList (xs : List Nat) : Nat := Id.run do
  let mut s := 0
  for x in xs do
    s := s + x
  return s

def pick (b : Bool) : Nat := Id.run do
  if b then
    return 1
  else
    pure 2

def unwrap (o : Option Nat) : Nat := Id.run do
  match o with
  | some v => pure v
  | none => pure 0

def loop (n : Nat) : Nat := Id.run do
  let mut k := n
  while k > 0 do
    k := k - 1
  unless k == 0 do
    k := 0
  return k

def addOpt (a b : Option Nat) : Option Nat := do
  let x ← a
  let y ← b
  pure (Nat.add x y)

def deeper (a : Option Nat) : Option Nat := do
  let x ←
    a
  pure x

def argLines (n : Nat) : Nat := Id.run do
  let x := Nat.add n
    n
  pure
    x

def semis (n : Nat) : Nat := Id.run do let x := n; let y := x; pure y

def semisLines (n : Nat) : Nat := Id.run do
  let x := n; let y := x
  pure y

def braces (n : Nat) : Nat := Id.run do { let x := n; pure x }

def nested (n : Nat) : Nat := Id.run (do
  let x := n
  pure x)

def letElse (o : Option Nat) : Nat := Id.run do
  let some v := o | pure 0
  pure v

def tryCatch (n : Nat) : IO Nat := do
  try
    pure n
  catch e =>
    throw e
  finally
    pure ()

def noValue (b : Bool) : IO Unit := do
  if b then
    return
  pure ()

def termIf (b : Bool) : Nat := Id.run do
  let x := 1
  if b then pure x else pure 0

def interp (n : Nat) : String := s!"n = {n}"

theorem do_after (p : Prop) (hp : p) : p := hp
