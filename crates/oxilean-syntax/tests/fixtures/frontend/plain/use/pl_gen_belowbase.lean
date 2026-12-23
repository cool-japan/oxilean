-- W11 S4v, seventh run (found in its review): the port holds `Q.below` from a structure Lean
-- refused (a field written twice); the inductive predicate `Q` declared AFTER it makes Lean
-- generate `Q.below` with constructors of its own. Control: `Q.Other` (an uppercase
-- component: no generator makes it) registers.
structure Q.below where
  a : Nat
  a : Nat
inductive Q : Nat → Prop where
  | zero : Q 0
  | step (n : Nat) (h : Q n) : Q (n+1)
syntax (name := Q.Other) "zzC0" : term
#check (zzC0)
syntax (name := Q.below.zero) "zzA1" : term
#check (zzA1)
syntax (name := Q.below.free_name) "zzC1" : term
#check (zzC1)
#print Q.below
