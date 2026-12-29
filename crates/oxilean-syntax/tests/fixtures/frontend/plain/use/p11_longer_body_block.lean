import Lean
namespace Nlo11
open Lean Parser
def zzblo11.alts : Parser := leading_parser "zzilo11 "
mutual
@[term_parser] def zzblo11 : Parser := leading_parser "zzklo11 " >> zzblo11.alts
@[term_parser] def zzclo11 : Parser := leading_parser "zznlo11 " >> zzblo11.alts
end
end Nlo11
example (zzklo11 : Nat) : Nat := zzklo11
example (zznlo11 : Nat) : Nat := zznlo11
