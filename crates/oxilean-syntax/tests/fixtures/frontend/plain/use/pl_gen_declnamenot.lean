-- `with_decl_name%` in a `notation`: the use gives the name, so `Zed.go` exists (`Zed` does not).
syntax (name := Zed.other) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
notation "nn! " n " ; " e => with_decl_name% n e
def f : Nat := nn! Zed ; (let rec go : Nat → Nat := fun n => n; go 1)
#guard_msgs (drop error) in
syntax (name := Zed.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @Zed.go
