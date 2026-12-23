-- A-M2, the uppercase half: `F.Go` exists.
macro "recm! " x:ident : term => `(let rec $x:ident : Nat → Nat := fun n => n; $x 1)
def G : Nat := 1
def F : Nat := recm! Go
syntax (name := G.Go) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := F.Go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @F.Go
