import H.Impl
/-! S4h entry 2: `attribute [implemented_by]` on a constant of an imported module (Lean refuses:
`Attributes.lean:327`, declaration in an imported module). -/
open Lean
unsafe def hImpl3 : ParserDescr := ParserDescr.symbol "hC"
def hPd3 : ParserDescr := ParserDescr.symbol "hD"
attribute [implemented_by hImpl3] Lean.Parser.Term.app
