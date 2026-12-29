import Lean
open Lean Parser
initialize register_parser_alias "zzalias" ident
namespace A
syntax zzitem := "zzin"
macro "zzml" : command => `(syntax "zzkl " zzitem : term)
macro "zzmd" : command => `(@[term_parser] def zzd : Lean.Parser.Parser := leading_parser "zzk70 " >> Lean.Parser.ident)
end A
