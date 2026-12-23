-- The use stands in a binder of a `variable` command: `S.go` is a root constant.
macro "recm! " x:ident : term => `(let rec $x:ident : Nat → Nat := fun n => n; $x 1)
structure S where
  a : Nat
syntax (name := S.other) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
def fooS (h : Nat := by exact recm! S.go) : Nat := h
section
variable (x : Fin (fooS + 1))
def dx : Nat := x.val
end
#guard_msgs (drop error) in
syntax (name := S.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @S.go
