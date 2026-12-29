import Lean
section
open Lean Parser
namespace Adb15
def zzbdb15.alts : Parser := symbol "zzidb15"
end Adb15
namespace Ndb15
export Adb15 (zzbdb15.alts)
@[term_parser] def zzbdb15 : Parser := leading_parser "zzkdb15 " >> zzbdb15.alts
end Ndb15
end
example (zzkdb15 : Nat) : Nat := zzkdb15
