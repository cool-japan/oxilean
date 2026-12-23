-- A-M1: the projection of the rewritten parent is `S.toBar`.
import PlGenH
syntax (name := C0.toBar) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := S.toBar) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @S.toBar
