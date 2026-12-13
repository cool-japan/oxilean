-- W11 S4n entry 5 (a) (probe probes5/Partial.lean): the allow-list's controls: unsafe, a doc comment, protected, inline and a parser attribute leave the code as written
import Lean
open Lean Parser

namespace N
/-- A documented unsafe parser. -/
protected unsafe def pU : Parser := ident >> ident
syntax "fooU " N.pU : term
end N
#check fooU a b
@[inline, term_parser] def fooIn := leading_parser "fooIn " >> ident
#check fooIn a
