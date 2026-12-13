import Lean
/-! S4h entry 2: a module whose `ParserDescr` constant has `@[implemented_by]` with a safe
implementation; an importer names it. -/
open Lean

def hsImpl : ParserDescr := ParserDescr.symbol "hsB"
@[implemented_by hsImpl] def hsPd : ParserDescr := ParserDescr.symbol "hsA"
