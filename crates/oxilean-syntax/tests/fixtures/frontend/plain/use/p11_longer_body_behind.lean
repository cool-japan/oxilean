import Lean
namespace Nlo13
open Lean Parser
@[term_parser] def zzblo13 : Parser := leading_parser "zzklo13 " >> zzblo13.alts
def zzblo13.alts : Parser := leading_parser "zzilo13 "
end Nlo13
example (zzklo13 : Nat) : Nat := zzklo13
