import Lean
section
open Lean Parser
def zzbdb6.toAdb6 : Parser := symbol "zzidb6"
class Adb6 (n : Nat) where a : Nat
class Ndb6.zzbdb6 (n : Nat) extends Adb6 n where b : Nat
namespace Ndb6.Mdb6
@[term_parser] def zzbdb6 : Parser := leading_parser "zzkdb6 " >> zzbdb6.toAdb6
end Ndb6.Mdb6
end
example (zzkdb6 : Nat) : Nat := zzkdb6
