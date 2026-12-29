import Lean
section
open Lean Parser
def zzbdb16.eq_def : Parser := symbol "zzidb16"
namespace Ndb16
@[term_parser] def zzbdb16 : Parser := leading_parser "zzkdb16 " >> zzbdb16.eq_def
end Ndb16
end
example (zzkdb16 : Nat) : Nat := zzkdb16
