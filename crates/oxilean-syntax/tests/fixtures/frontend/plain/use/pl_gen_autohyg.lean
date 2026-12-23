-- A template that writes its `let rec` without hygiene, in a stored tactic: `goH` lies below the
-- definition that uses it, and no other name is in doubt.
set_option hygiene false in
macro "mkq! " : term => `(let rec goH : Nat → Nat := fun n => n; goH 1)
def foo (h : Nat := by exact mkq!) : Nat := h
def f : Nat := foo
syntax (name := f.other) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := f.goH) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @f.goH
