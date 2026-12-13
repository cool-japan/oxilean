import Lean
open Lean Parser
def w11eP (p : Parser) : Parser := Lean.Parser.symbol "w11e" >> p
@[combinator_parenthesizer w11eP] def w11eP.parenthesizer (p : Lean.PrettyPrinter.Parenthesizer) : Lean.PrettyPrinter.Parenthesizer := p
@[combinator_formatter w11eP] def w11eP.formatter (p : Lean.PrettyPrinter.Formatter) : Lean.PrettyPrinter.Formatter := p
initialize register_parser_alias "w11dP" w11eP
