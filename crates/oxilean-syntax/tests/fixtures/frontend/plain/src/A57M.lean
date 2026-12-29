import Lean
open Lean Parser
namespace Q
@[scoped term_parser] def p : Parser := node `N.N.c ("zzin57b" >> ident)
end Q
