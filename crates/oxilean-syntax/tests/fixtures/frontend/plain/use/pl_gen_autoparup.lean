-- The same with an uppercase name.
macro "recm! " x:ident : term => `(let rec $x:ident : Nat → Nat := fun n => n; $x 1)
def E : Nat := 1
syntax (name := E.Other) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
def foo (h : Nat := by exact recm! Go) : Nat := h
def F : Nat := foo
#guard_msgs (drop error) in
syntax (name := F.Go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @F.Go
