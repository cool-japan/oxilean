import Lean
section
open Lean Parser
def Adb14.zzbdb14.alts : Parser := symbol "zzidb14"
def Adb14.zzbdb14 : Parser := symbol "zzjdb14"
namespace Ndb14
open Adb14 (zzbdb14)
@[term_parser] def zzbdb14 : Parser := leading_parser "zzkdb14 " >> zzbdb14.alts
end Ndb14
end
example (zzkdb14 : Nat) : Nat := zzkdb14
