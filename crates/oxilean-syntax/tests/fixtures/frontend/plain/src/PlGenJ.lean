-- `with_decl_name% Zw e`: the module holds `Zw.go`, not `f.go` (`pl_gen_declnameimp`).
def f : Nat := with_decl_name% Zw (let rec go : Nat → Nat := fun n => n; go 1)
def g : Nat := 1
