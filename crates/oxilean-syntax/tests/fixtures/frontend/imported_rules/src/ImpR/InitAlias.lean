import Lean

-- An `initialize` whose body registers a parser alias by calling `Parser.registerAlias` itself
-- (not through the `register_parser_alias` term): Lean runs the `[init]` declaration in every
-- importer (`runInitAttrs`, `Lean/Compiler/InitAttr.lean`, lines 196-242), so the alias is in
-- force there. A body the port does not read is user code run in the importers.
open Lean Parser
def impRiP (p : Parser) : Parser := p
@[combinator_parenthesizer impRiP] def impRiP.parenthesizer (p : Lean.PrettyPrinter.Parenthesizer) : Lean.PrettyPrinter.Parenthesizer := p
@[combinator_formatter impRiP] def impRiP.formatter (p : Lean.PrettyPrinter.Formatter) : Lean.PrettyPrinter.Formatter := p
initialize
  Parser.registerAlias `impRiAlias ``impRiP impRiP
  PrettyPrinter.Formatter.registerAlias `impRiAlias impRiP.formatter
  PrettyPrinter.Parenthesizer.registerAlias `impRiAlias impRiP.parenthesizer
