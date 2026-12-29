import Lean
open Lean Parser
def zzunP (p : Parser) : Parser := node `N.N.X.c p
def zzunP.parenthesizer (p : Lean.PrettyPrinter.Parenthesizer) : Lean.PrettyPrinter.Parenthesizer := p
def zzunP.formatter (p : Lean.PrettyPrinter.Formatter) : Lean.PrettyPrinter.Formatter := p
initialize register_parser_alias "zzun" zzunP
def zzduP (p : Parser) : Parser := node `N.N.X.d p
def zzduP.parenthesizer (p : Lean.PrettyPrinter.Parenthesizer) : Lean.PrettyPrinter.Parenthesizer := p
def zzduP.formatter (p : Lean.PrettyPrinter.Formatter) : Lean.PrettyPrinter.Formatter := p
initialize register_parser_alias "zzdu" zzduP
namespace A
private syntax zzitem := "zzina"
macro "zzm1" : command => `(syntax "zzk1 " zzitem : term)
syntax zzpub := "zzinp"
macro "zzm2" : command => `(syntax "zzk2 " zzpub : term)
local syntax (name := zzloc) "zzinl" : term
macro "zzm3" : command => `(syntax "zzk3 " zzloc : term)
end A
