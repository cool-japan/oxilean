-- The same made by a macro of the file, below a structure without parents: `Zed.go` exists.
structure Zed where
  a : Nat
syntax (name := Zed.other) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
macro "wm! " n:ident x:ident : term =>
  `(with_decl_name% $n (let rec $x:ident : Nat → Nat := fun n => n; $x 1))
def f : Nat := wm! Zed go
#guard_msgs (drop error) in
syntax (name := Zed.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @Zed.go
