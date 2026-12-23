-- The name written without hygiene as the argument of another macro in the template.
structure S where
  a : Nat
syntax (name := S.other) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
macro "recm! " x:ident : term => `(let rec $x:ident : Nat → Nat := fun n => n; $x 1)
set_option hygiene false in
macro "mkr! " : term => `(recm! S.go)
variable (h : Fin mkr!)
def dx (n : Nat) : Nat := n
#guard_msgs (drop error) in
syntax (name := S.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @S.go
