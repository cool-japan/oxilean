import Lean
/-! S4h entry 2: `@[extern]` on a `ParserDescr` constant whose text is a literal constructor
application. Lean's compiled code of an extern constant calls the native symbol (here none
exists), so `syntax` naming it cannot use the text value. -/
open Lean

@[extern "oxilean_w11_no_such_symbol"] def pdE : ParserDescr := ParserDescr.symbol "extA"
syntax "extuse " pdE : term
#check extuse extA
