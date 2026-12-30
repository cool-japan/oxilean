import Lean
open Lean Parser
macro "mkvar " x:ident t:term : command => `(variable ($x : $t))
section
mkvar other Parser
def q : Parser := ident
end
syntax (name := fq) "fooQ " q : term
@[macro fq] def fqm : Macro := fun _ => `(3)
example : Nat := fooQ x
