-- W11 S4o entry 2: the GLOBAL form, `set_option maxRecDepth 4` on its own line, then a parser definition and a `syntax`
import Lean
open Lean Parser
-- control
def p0 : Parser := ident >> ident
syntax "foo0 " p0 : term
#check foo0 a b
set_option maxRecDepth 4
def p1 : Parser := ident >> ident
syntax "foo1 " p1 : term
#check foo1 a b
