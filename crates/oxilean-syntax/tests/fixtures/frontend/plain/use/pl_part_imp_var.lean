import PlPartVarM
open Lean Parser
#guard_msgs (drop error) in
syntax "fooQ " q : term
example (fooQ : Nat) : Nat := fooQ
