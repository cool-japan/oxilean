import Lean
open Lean Parser
def w11dP (p : Parser) : Parser := p
@[combinator_parenthesizer w11dP] def w11dP.parenthesizer (p : Lean.PrettyPrinter.Parenthesizer) : Lean.PrettyPrinter.Parenthesizer := p
@[combinator_formatter w11dP] def w11dP.formatter (p : Lean.PrettyPrinter.Formatter) : Lean.PrettyPrinter.Formatter := p
initialize register_parser_alias w11dP
