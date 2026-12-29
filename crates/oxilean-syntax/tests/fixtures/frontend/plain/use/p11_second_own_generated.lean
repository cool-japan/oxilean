import Lean
macro (name := instReprSv3) "zzmv3" : command => `(syntax "zzkv3 " instReprSv3 : term)
namespace Nv3
structure Sv3 where x : Nat deriving Repr
zzmv3
end Nv3
example (zzkv3 : Nat) : Nat := zzkv3
