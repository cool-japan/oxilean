theorem le1 (p : Prop) (hp : p) : p ∧ p := by
  constructor
 exact hp
def ok1 := 1
theorem le2 (p : Prop) (hp : p) : p := by
exact hp
def ok2 := 2
def le3 : IO Unit := do
  IO.println "a"
 IO.println "b"
def ok3 := 3
def le4 := match 1 with
| 0 => 1
  | _ => 2
def ok4 := 4
theorem le5 (p : Prop) (hp : p) : p ∧ p := by
  constructor
  · exact hp
    exact hp
def ok5 := 5
theorem le6 (p : Prop) (hp : p) : p := by exact
  hp
def ok6 := 6
def le7 := fun x =>
x
def ok7 := 7
structure Le8 where
x : Nat
def ok8 := 8
theorem le9 : True ∧ True := by
  constructor
  case left =>
  trivial
  case right => trivial
def ok9 := 9
def le10 := (1
+ 2)
def ok10 := 10
def le11 : Nat := by
  exact 1;
def ok11 := 11
theorem le12 : True := by {
trivial }
def ok12 := 12
