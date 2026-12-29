import Lean
section
open Lean Parser
namespace A
def zzp : Parser := leading_parser "zzina"
def zzfP (p : Parser) : Parser := p
def zzfP.parenthesizer (p : Lean.PrettyPrinter.Parenthesizer) : Lean.PrettyPrinter.Parenthesizer := p
def zzfP.formatter (p : Lean.PrettyPrinter.Formatter) : Lean.PrettyPrinter.Formatter := p
macro "zzmal" : command => `(initialize register_parser_alias "zzfa" zzfP)
zzmal
initialize register_parser_alias "zzfb" zzfP
end A
end
