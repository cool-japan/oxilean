-- The definition of PlGenU declares `S.go`. No free control: every name of the file is in doubt.
import PlGenU
#guard_msgs (drop error) in
syntax (name := S.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @S.go
