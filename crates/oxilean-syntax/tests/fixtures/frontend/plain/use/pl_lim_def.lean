-- W11 S4o entry 2 (finding N2 of the S4n check): a limit lowered below its default by `set_option … in` before a parser definition: Lean fails it
import Lean
open Lean Parser
-- control
def p0 : Parser := ident >> ident
syntax "foo0 " p0 : term
#check foo0 a b
set_option maxRecDepth 4 in
def p1 : Parser := ident >> ident
syntax "foo1 " p1 : term
#check foo1 a b
