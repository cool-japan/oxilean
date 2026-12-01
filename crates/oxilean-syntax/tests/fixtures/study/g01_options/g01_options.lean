import Lean
/-- A plain (default) -/ def a1 := 1
/-! M1 plain module doc (default) -/
set_option doc.verso true
/-- B verso *b* -/ def b1 := 1
/-! M2 verso -/
section
set_option doc.verso false
/-- C plain -/ def c1 := 1
end
/-- D verso after end -/ def d1 := 1
namespace X.Y
set_option doc.verso false
/-- E plain -/ def e1 := 1
end X.Y
/-- F verso: end X.Y popped both scopes -/ def f1 := 1
namespace P.Q
set_option doc.verso false
end Q
/-- G verso: inside P, only scope Q popped -/ def g1 := 1
end P
section S
set_option doc.verso 1
/-- H verso: ill-typed standalone value rejected, option unchanged -/ def h1 := 1
end S
set_option doc.verso false
set_option doc.verso true in
/-- I verso via command in -/ def i1 := 1
/-- J plain: the in form ended -/ def j1 := 1
set_option doc.verso true in
set_option pp.all true in
/-- K verso: nested in -/ def k1 := 1
open Nat in
set_option doc.verso true in
/-- K2 verso: open in, then set_option in -/ def k2 := 1
def l1 : Nat := set_option doc.verso true in let rec /-- L verso term-level -/ go : Nat := 1; go
def m1 : Nat := let rec /-- M plain -/ go : Nat := 1; go
def n1 : Nat := set_option doc.verso 1 in let rec /-- N plain: Nat value reads false -/ go : Nat := 1; go
def o1 : Nat := set_option doc.verso "true" in let rec /-- O plain: String value -/ go : Nat := 1; go
theorem p1 : True := by
  set_option doc.verso true in
  exact (let rec /-- P verso tactic-level -/ go : Nat := 1; trivial)
theorem q1 : True := by
  exact (let rec /-- Q plain -/ go : Nat := 1; trivial)
set_option doc.verso true
/-- R plain: #guard_msgs uses plainDocComment -/
#guard_msgs in
#check 1
set_option doc.verso.module false
/-! M3 plain: doc.verso.module explicitly false beats doc.verso true -/
/-- S verso: doc comments do not read doc.verso.module -/ def s1 := 1
set_option doc.verso false
set_option doc.verso.module true
/-! M4 verso: doc.verso.module true with doc.verso false -/
section
set_option doc.verso true
set_option doc.verso.module 0 in
/-! M5 plain: doc.verso.module present with a Nat value reads false -/
end
mutual
/-- T plain: doc.verso false here -/ def t1 : Nat := 1
end
/-- U plain -/ def u1 := 1
