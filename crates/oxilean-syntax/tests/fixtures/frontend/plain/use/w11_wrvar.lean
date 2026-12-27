import Lean
open Lean Parser
macro "mkvar " x:ident : command => `(variable ($x : Parser))
section
variable (ident : Parser)
def q : Parser := ident
end
#guard_msgs (drop error) in
syntax "fooQ " q : term
example (fooQ : Nat) : Nat := fooQ
