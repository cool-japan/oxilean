-- The macro use stands in the `autoParam` tactic of `foo`; Lean runs it in `f`, whose text shows
-- no macro (`Lean/Elab/App.lean:827-854`). Before `foo` a name below a definition is free.
macro "recm! " x:ident : term => `(let rec $x:ident : Nat → Nat := fun n => n; $x 1)
def e : Nat := 1
syntax (name := e.other) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
def foo (h : Nat := by exact recm! go) : Nat := h
def f : Nat := foo
#guard_msgs (drop error) in
syntax (name := f.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @f.go
