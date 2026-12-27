import Lean
open Lean Parser
macro "mksec" : command => `(section)
section
variable (ident : Parser)
section
end
def q : Parser := ident
#guard_msgs (drop error) in
syntax "fooQ " q : term
example (fooQ : Nat) : Nat := fooQ
end
