module
public import Lean
public section
open Lean Parser
def w11vP (p : Parser) : Parser := p
@[combinator_parenthesizer w11vP] def w11vP.parenthesizer (p : Lean.PrettyPrinter.Parenthesizer) : Lean.PrettyPrinter.Parenthesizer := p
@[combinator_formatter w11vP] def w11vP.formatter (p : Lean.PrettyPrinter.Formatter) : Lean.PrettyPrinter.Formatter := p
initialize register_parser_alias w11vP
end
