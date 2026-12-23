-- The importer of a module with a `with_decl_name%`: `Zw.go` exists.
import PlGenJ
syntax (name := Zw0.go) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := Zw.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @Zw.go
