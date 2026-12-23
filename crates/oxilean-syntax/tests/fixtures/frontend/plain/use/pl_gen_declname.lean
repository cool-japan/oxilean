-- `with_decl_name% Zed e` elaborates `e` below the name `Zed`: its `let rec go` is `Zed.go`.
def f : Nat := with_decl_name% Zed (let rec go : Nat → Nat := fun n => n; go 1)
syntax (name := Zed0.go) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := Zed.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @Zed.go
