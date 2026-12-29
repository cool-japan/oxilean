import Lean
section
open Lean Parser
def zzbdb12.formatter : Parser := symbol "zzidb12"
syntax (name := Ndb12.zzbdb12) "zzjdb12 " : term
namespace Ndb12.Mdb12
@[term_parser] def zzbdb12 : Parser := leading_parser "zzkdb12 " >> zzbdb12.formatter
end Ndb12.Mdb12
end
example (zzkdb12 : Nat) : Nat := zzkdb12
