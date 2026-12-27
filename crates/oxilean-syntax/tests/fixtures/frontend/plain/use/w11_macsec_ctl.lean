import Lean
open Lean Parser
macro "mksec" : command => `(section)
section
mksec
variable (ident : Parser)
end
def q : Parser := ident
syntax (name := fq) "fooQ " q : term
@[macro fq] def fqm : Macro := fun _ => `(3)
example : Nat := fooQ x
end
