-- The `where` theorem with `@[ext]` is an import's.
import PlGenX
syntax (name := e.gu_iff) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := d.go_iff) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @d.go_iff
