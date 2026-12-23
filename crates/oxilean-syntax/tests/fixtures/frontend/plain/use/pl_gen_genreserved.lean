-- A reserved name below a constant a `syntax` command names itself.
syntax "foo" : term
syntax (name := termFoo.free) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := termFoo.eq_1) "zz1" : term
example (zz1 : Nat) : Nat := zz1
