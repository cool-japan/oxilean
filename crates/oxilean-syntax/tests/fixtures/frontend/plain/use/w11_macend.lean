import Lean
open Lean Parser
macro "mkend" : command => `(end)
section
variable (ident : Parser)
mkend
def q : Parser := ident
syntax "fooQ " q : term
#guard_msgs (drop error) in
example : Nat := fooQ x
-- last: with the token `fooQ` this binder does not parse
example (fooQ : Nat) : Nat := fooQ
