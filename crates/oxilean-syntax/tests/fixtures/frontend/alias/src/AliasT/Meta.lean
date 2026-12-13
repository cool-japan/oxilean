module
public import Lean
public meta section
open Lean Parser
def w11mP (p : Parser) : Parser := p
@[combinator_parenthesizer w11mP] def w11mP.parenthesizer (p : Lean.PrettyPrinter.Parenthesizer) : Lean.PrettyPrinter.Parenthesizer := p
@[combinator_formatter w11mP] def w11mP.formatter (p : Lean.PrettyPrinter.Formatter) : Lean.PrettyPrinter.Formatter := p
initialize register_parser_alias w11mP
end
