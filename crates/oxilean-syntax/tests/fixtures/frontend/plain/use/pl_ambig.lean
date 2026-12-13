-- W11 S4n entry 5 (c) (probe probes5/Ambig2.lean): a parser and a String reading of one name in a parser body (two open namespaces)
import Lean
open Lean Parser
-- Entry 5 (c): one parser and one String reading of a name (two open namespaces)
namespace A
def p : Parser := ident
end A
namespace B
def p : String := "kwx"
end B
open A B
def q : Parser := p
syntax "fooQ2 " q : term
#check fooQ2 a
#check fooQ2 kwx
