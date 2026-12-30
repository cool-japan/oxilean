import Lean
open Lean Parser
namespace Ucd2
def Nat := String
end Ucd2
macro "zzmkcd2" n:ident : command => `(variable ($n : Nat))
namespace Ucd2
zzmkcd2 zzncd2
example : zzncd2 = zzncd2 + 0 := rfl
example : _root_.Nat := zzncd2
end Ucd2
