import Lean
open Lean Parser
macro "mkvar " x:ident : command => `(variable ($x : Parser))
section
mkvar other
def q : Parser := ident
end
syntax (name := fq) "fooQ " q : term
@[macro fq] def fqm : Macro := fun _ => `(3)
example : Nat := fooQ x
