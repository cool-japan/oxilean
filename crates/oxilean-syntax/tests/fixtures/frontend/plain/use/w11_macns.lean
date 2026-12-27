import Lean
open Lean Parser
macro "mkns " x:ident : command => `(namespace $x)
section
variable (ident : Parser)
mkns NS
end NS
def q : Parser := ident
#guard_msgs (drop error) in
syntax "fooQ " q : term
example (fooQ : Nat) : Nat := fooQ
end
