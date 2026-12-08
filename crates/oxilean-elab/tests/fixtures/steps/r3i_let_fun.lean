-- Untyped `let` and `fun _` binders (round 4, S2-06): the type of `let x := v` is the type of
-- `v`; a `fun` binder takes its type from the expected type or the argument; a metavariable
-- nothing determines is named for what it is.

def c1 (n : Nat) : Nat :=
  let x := n
  let y := x
  y

theorem c2 (p : Prop) (hp : p) : p := (fun _ => hp) (Nat.succ Nat.zero)

theorem c3 (a : Nat) : a = a :=
  let b := a
  rfl

def c4 (n : Nat) : Nat :=
  let f := fun x => Nat.succ x
  f n

def c5 : Nat → Nat := fun x => x

def c6 (n : Nat) : Nat :=
  let x := n
  let y := Nat.succ x
  let z := y
  z

def c7 := fun x => x

def c8 : Nat := (fun _ => 0) 5

def c9 (b : Bool) : Nat := if b then 1 else 0

def c10 : Nat := _
