-- The template without hygiene is used in the `variable` command of PlGenN.
import PlGenN
syntax (name := goFree) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := goH) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @goH
