def q1 (xs : List Nat) : IO Unit := do
  for x in xs, h : y in xs do
    IO.println (x + y)
def q2 (f : Nat → IO Nat) (g : IO Nat) : IO Nat := do
  let r := (← f (← g)) + 1
  return r
def q3 (o : Option Nat) : IO Nat := do
  let some x ← pure o | throw (IO.userError "none")
  if h : x = 0 then
    return 0
  else
    return x
def q4 : IO Unit := do
  let f := fun (x : Nat) => do
    IO.println x
    pure x
  discard <| f 1
def q5 (xs : List (Option Nat)) : IO Unit := do
  for x? in xs do
    match x? with
    | some x => do
      IO.println x
    | none => continue
def q6 : IO Unit := do
  let mut s := 0
  for i in [0:10:2] do
    s := s + i
  IO.println s
def q7 : Id Nat := do
  let mut (a, b) := (1, 2)
  a := a + b
  return a
def q8 : IO Unit := do
  if true then IO.println "t" else IO.println "f"
  unless false do IO.println "u"
def q9 : IO Unit := do
  try
    pure ()
  catch _ : IO.Error =>
    pure ()
def q10 : IO Unit := do
  let x ← do
    let y ← pure 1
    pure (y + 1)
  IO.println x
def q11 : StateT Nat IO Unit := do
  let s ← get
  modify fun n => n + s
  liftM (pure ()) >>= fun _ => pure ()
def q12 : IO Unit := do
  let rec go (n : Nat) : IO Unit := do
    if n == 0 then return
    go (n - 1)
  go 3
def q13 : IO Unit := do
  for x in [1, 2] do
    for y in [3, 4] do
      if x + y > 5 then break
def q14 : Except String Unit := do
  throw "e"
def q15 : IO Unit := do
  let arr := #[1, 2, 3]
  for h : i in [:arr.size] do
    IO.println arr[i]
def q16 : IO Unit := do
  let x : Nat ← pure 3
  let y : Nat := x
  pure ()
def q17 : IO Unit := do
    IO.println "deeper indent"
    IO.println "same"
def q18 : IO Unit := do IO.println "one"
                        IO.println "two"
def q19 : IO Unit := do
  (IO.println "paren")
  IO.println <| "pipe"
def q20 : IO Unit := do
  let _ ← IO.getStdin
  return ()
