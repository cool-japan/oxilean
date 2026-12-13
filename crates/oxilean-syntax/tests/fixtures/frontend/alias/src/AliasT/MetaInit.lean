module
public import Lean
public section
open Lean Parser
meta def w11iP (p : Parser) : Parser := p
@[combinator_parenthesizer w11iP] meta def w11iP.parenthesizer (p : Lean.PrettyPrinter.Parenthesizer) : Lean.PrettyPrinter.Parenthesizer := p
@[combinator_formatter w11iP] meta def w11iP.formatter (p : Lean.PrettyPrinter.Formatter) : Lean.PrettyPrinter.Formatter := p
meta initialize register_parser_alias w11iP
end
