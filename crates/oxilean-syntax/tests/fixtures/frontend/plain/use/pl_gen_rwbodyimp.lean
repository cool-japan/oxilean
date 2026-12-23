-- A LOCAL rule on an application rewrote the body of `u` in the module: `u.go` exists.
import PlGenI
syntax (name := u0.go) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := u.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @u.go
