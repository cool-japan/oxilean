import Lean
open Lean Parser
macro "mkvar " x:ident : command => `(variable ($x : Parser))
section
mkvar ident
def q : Parser := ident
end
#guard_msgs (drop error) in
syntax "fooQ " q : term
example (fooQ : Nat) : Nat := fooQ
