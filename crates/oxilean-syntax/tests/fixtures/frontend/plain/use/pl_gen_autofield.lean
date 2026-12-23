-- The stored tactic of a structure's field runs where the structure instance is written.
macro "recm! " x:ident : term => `(let rec $x:ident : Nat → Nat := fun n => n; $x 1)
syntax (name := goFree) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
structure C where
  c : Nat := by exact recm! goC
def g : C := {}
#guard_msgs (drop error) in
syntax (name := g.goC) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @g.goC
