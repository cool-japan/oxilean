import Lean
syntax instReprP := "zzin13"
namespace T13
structure P where x : Nat deriving Repr
end T13
section
open T13
macro "zzt13" : command => `(syntax "zzu13 " instReprP : term)
end
zzt13
example : Nat := zzu13 zzin13
example : Nat := zzu13 0
