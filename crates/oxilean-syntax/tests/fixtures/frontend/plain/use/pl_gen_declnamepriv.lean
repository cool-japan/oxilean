module
-- The macro that sets the declaration name comes from a private import of PlGenL: this file does
-- not load it, and `Zed.go` exists. No free control: every name of the file is in doubt here.
import PlGenL
#guard_msgs (drop error) in
syntax (name := Zed.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @Zed.go
