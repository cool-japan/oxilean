-- A-M2: `let rec` made by a term macro of the file is named by its use: `f.go` exists.
macro "recm! " x:ident : term => `(let rec $x:ident : Nat → Nat := fun n => n; $x 1)
def g : Nat := 1
def f : Nat := recm! go
syntax (name := g.go) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := f.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @f.go
