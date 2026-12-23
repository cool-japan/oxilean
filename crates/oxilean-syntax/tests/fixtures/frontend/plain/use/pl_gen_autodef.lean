-- `autoParam` written as an identifier: its syntax constant is made by code, which names the
-- `let rec` as it likes.
import Lean
syntax (name := goFree) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
def tac : Lean.Syntax := Lean.Unhygienic.run do
  let x := Lean.mkIdent `goV
  `(tactic| exact (let rec $x:ident : Nat → Nat := fun n => n; $x 1))
def foo (h : autoParam Nat tac) : Nat := h
def f : Nat := foo
#guard_msgs (drop error) in
syntax (name := f.goV) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @f.goV
