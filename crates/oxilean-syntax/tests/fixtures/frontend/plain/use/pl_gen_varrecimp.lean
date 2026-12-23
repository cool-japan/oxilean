-- PlGenO names the `let rec` of a `variable` binder by the argument of a macro.
-- No free control: every name of the file is in doubt here.
import PlGenO
#guard_msgs (drop error) in
syntax (name := S.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @S.go
