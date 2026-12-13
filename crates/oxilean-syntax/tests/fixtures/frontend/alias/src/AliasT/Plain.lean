module
public import Lean
public section
open Lean Parser
def w11pP (p : Parser) : Parser := p
@[combinator_parenthesizer w11pP] def w11pP.parenthesizer (p : Lean.PrettyPrinter.Parenthesizer) : Lean.PrettyPrinter.Parenthesizer := p
@[combinator_formatter w11pP] def w11pP.formatter (p : Lean.PrettyPrinter.Formatter) : Lean.PrettyPrinter.Formatter := p
initialize register_parser_alias w11pP
end
