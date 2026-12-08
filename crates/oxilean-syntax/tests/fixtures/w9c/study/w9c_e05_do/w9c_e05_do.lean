def d01 : IO Unit := do
  let x := 1
  let mut y := 2
  y := y + x
  IO.println s!"done"
def d02 : IO Nat := do
  let r ← pure 1
  let s <- pure 2
  return r + s
def d03 (xs : List Nat) : Id Nat := do
  let mut acc := 0
  for x in xs do
    acc := acc + x
  return acc
def d04 (xs : Array Nat) : Id Nat := do
  let mut acc := 0
  for h : i in [0:xs.size] do
    acc := acc + i
  pure acc
def d05 : IO Unit := do
  let mut i := 0
  while i < 3 do
    i := i + 1
  repeat
    if i > 5 then break
    i := i + 1
def d06 (n : Nat) : Id Nat := do
  if n = 0 then
    return 1
  unless n > 2 do
    return 2
  pure 3
def d07 : IO Unit := do
  try
    throw <| IO.userError "x"
  catch e =>
    IO.eprintln e
  finally
    pure ()
def d08 (o : Option Nat) : Id Nat := do
  let some x := o | return 0
  return x
def d09 (o : Option Nat) : Id Nat := do
  match o with
  | some x => return x
  | none => return 0
def d10 : IO Unit := do
  let mut xs := #[]
  for x in [1, 2, 3], y in [4, 5, 6] do
    if x = 2 then continue
    xs := xs.push (x + y)
  IO.println (repr xs)
def d11 : Option Nat := do
  let x ← some 1
  let y ← (some 2 : Option Nat)
  guard (x < y)
  pure (x + y)
def d12 : IO Unit := do
  let (a, b) := (1, 2)
  let ⟨c, d⟩ := (a, b)
  discard <| pure (c + d)
def d13 : StateM Nat Unit := do
  modify (· + 1)
  let s ← get
  set (s * 2)
def d14 : IO Unit := do IO.println "a"; IO.println "b"
def d15 : IO Unit := do
  have h : 1 = 1 := rfl
  let rec loop : Nat → IO Unit
    | 0 => pure ()
    | n + 1 => loop n
  loop 3
def d16 (xs : List Nat) : Id Nat := do
  let mut s := 0
  for x in xs do
    if x > 10 then
      break
    else
      s := s + x
  return s
def d17 : IO Unit := do
  let x ← IO.getStdout
  x.putStrLn "x"
  (← IO.getStdout).putStrLn "y"
def d18 : Except String Nat := do
  let r ← (pure 1 : Except String Nat)
  if r = 0 then throw "zero"
  return r
def d19 : IO Unit := do
  let mut x := 0
  x ← pure 2
  if let some y := some x then
    IO.println y
  else
    pure ()
def d20 : Id Unit := do
  let _ ← pure 0
  pure ()
