-- A `let rec` in a binder of a `variable` command whose name the macro's own code gives.
structure S where
  a : Nat
syntax (name := S.other) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
macro "mkh! " : term =>
  `(let rec $(Lean.mkIdent `S.go):ident : Nat → Nat := fun n => n; $(Lean.mkIdent `S.go) 1)
variable (h : Fin mkh!)
def dx (n : Nat) : Nat := n
#guard_msgs (drop error) in
syntax (name := S.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @S.go
