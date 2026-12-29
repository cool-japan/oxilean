import Lean
syntax instReprSv4 := "zzinv4"
macro "zzmv4" : command => `(syntax "zzkv4 " instReprSv4 : term)
namespace Nv4
structure Sv4 where x : Nat deriving Repr
zzmv4
end Nv4
example (zzkv4 : Nat) : Nat := zzkv4
