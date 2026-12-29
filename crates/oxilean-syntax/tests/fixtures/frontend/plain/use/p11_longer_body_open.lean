import Lean
namespace Alo14
end Alo14
namespace Nlo14
open Lean Parser Alo14
mutual
def _root_.Alo14.zzblo14.alts : Parser := leading_parser "zzilo14 "
@[term_parser] def zzblo14 : Parser := leading_parser "zzklo14 " >> zzblo14.alts
end
end Nlo14
example (zzklo14 : Nat) : Nat := zzklo14
