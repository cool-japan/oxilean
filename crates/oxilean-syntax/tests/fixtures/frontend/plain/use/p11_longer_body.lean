import Lean
namespace Nlo8
open Lean Parser
def zzblo8.alts : Parser := leading_parser "zzilo8 " >> ident
@[term_parser]
def zzblo8 := leading_parser:maxPrec
  ppAllowUngrouped >> "zzklo8 " >> zzblo8.alts
end Nlo8
example (zzklo8 : Nat) : Nat := zzklo8
example (zzilo8 : Nat) : Nat := zzilo8
