-- W11 S4o entry 2: `maxUniverseOffset` lowered to 0 before a parser definition and a `syntax`
import Lean
open Lean Parser
-- control
def p0 : Parser := ident >> ident
syntax "foo0 " p0 : term
#check foo0 a b
set_option maxUniverseOffset 0 in
def p1 : Parser := ident >> ident
set_option maxUniverseOffset 0 in
syntax "foo1 " p1 : term
#check foo1 a b
