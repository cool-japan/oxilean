-- The stored tactic is an import's: the file writes no macro. No free control: every name of the
-- file is in doubt.
import PlGenW
def f : Nat := foo
#guard_msgs (drop error) in
syntax (name := f.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @f.go
