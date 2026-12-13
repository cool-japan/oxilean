import Lean
/-! S4h entry 2: a module whose `ParserDescr` constant has `@[implemented_by]`; an importer names it. -/
open Lean

unsafe def hImpl : ParserDescr := ParserDescr.symbol "hB"
@[implemented_by hImpl] def hPd : ParserDescr := ParserDescr.symbol "hA"
