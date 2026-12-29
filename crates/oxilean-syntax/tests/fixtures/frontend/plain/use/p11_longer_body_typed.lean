import Lean
namespace Nlo9
open Lean Parser
private def zzblo9.alts : Parser := leading_parser "zzilo9 " >> ident
@[term_parser] def zzblo9 : Parser := leading_parser "zzklo9 " >> zzblo9.alts
end Nlo9
example (zzklo9 : Nat) : Nat := zzklo9
example (zzilo9 : Nat) : Nat := zzilo9
