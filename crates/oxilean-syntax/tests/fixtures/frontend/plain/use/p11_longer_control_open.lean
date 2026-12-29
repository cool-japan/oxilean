import Lean
section
open Lean Parser
namespace Ndb13
def Ndb13.zzbdb13.alts : Parser := symbol "zzidb13"
@[term_parser] def Ndb13.zzbdb13 : Parser := leading_parser "zzkdb13 " >> Ndb13.zzbdb13.alts
@[term_parser] def Ndb13.zzcdb13 : Parser := leading_parser "zzldb13 " >> zzbdb13.alts
end Ndb13
end
example (zzkdb13 : Nat) : Nat := zzkdb13
example (zzldb13 : Nat) : Nat := zzldb13
