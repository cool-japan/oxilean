-- W11 S4n entry 5 (a) (probe probes6/NcScalar.lean, control NcScalarCtl.lean): a noncomputable scalar read as the precedence of a later parser definition
import Lean
open Lean Parser
-- Entry 5 (a): a noncomputable scalar that a parser definition reads (precedence)
noncomputable def n : Nat := 50
def p : Parser := leading_parser:n "fooS " >> ident
syntax "x " p : term
#check x fooS a
