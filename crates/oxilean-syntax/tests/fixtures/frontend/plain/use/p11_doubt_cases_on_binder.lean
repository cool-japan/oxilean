import Lean
section
open Lean Parser
inductive Ndb19 | mk
namespace Ndb19
def zzgdb19 (casesOn : Parser) : Parser := casesOn
@[term_parser] def zzbdb19 : Parser := leading_parser "zzkdb19 " >> zzgdb19 ident
end Ndb19
end
example (zzkdb19 : Nat) : Nat := zzkdb19
