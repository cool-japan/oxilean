import Lean
open Lean Parser
def w11nP (p : Parser) : Parser := p
@[combinator_parenthesizer w11nP] def w11nP.parenthesizer (p : Lean.PrettyPrinter.Parenthesizer) : Lean.PrettyPrinter.Parenthesizer := p
@[combinator_formatter w11nP] def w11nP.formatter (p : Lean.PrettyPrinter.Formatter) : Lean.PrettyPrinter.Formatter := p
initialize register_parser_alias w11nP
