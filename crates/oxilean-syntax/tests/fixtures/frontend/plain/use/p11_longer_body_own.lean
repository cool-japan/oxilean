import Lean
namespace Nlo12
open Lean Parser
def zzblo12.alts : Parser := leading_parser "zzilo12 "
@[term_parser] def zzblo12 : Parser := leading_parser "zzklo12 " >> zzblo12.alts >> zzblo12
end Nlo12
example (zzklo12 : Nat) : Nat := zzklo12
