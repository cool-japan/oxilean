-- W11 S4o entry 2: `maxRecDepth` lowered before `declare_syntax_cat`: Lean fails it and the later `syntax` on the category
import Lean
open Lean Parser
-- control
def p0 : Parser := ident >> ident
syntax "foo0 " p0 : term
#check foo0 a b
set_option maxRecDepth 4 in
declare_syntax_cat mycat
syntax "foo8 " mycat : term
