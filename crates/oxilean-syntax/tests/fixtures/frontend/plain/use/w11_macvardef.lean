import Lean
open Lean Parser
macro "mkboth " x:ident d:ident : command => `(variable ($x : Parser)  def $d : Parser := $x)
section
mkboth ident q
end
#guard_msgs (drop error) in
syntax "fooQ " q : term
example (fooQ : Nat) : Nat := fooQ
