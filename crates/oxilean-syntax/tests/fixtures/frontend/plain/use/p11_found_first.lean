import Lean
namespace T8
structure S where x : Nat deriving Repr
namespace A
syntax instReprS := "zzin8"
macro "zzt8" : command => `(syntax "zzu8 " instReprS : term)
end A
end T8
zzt8
example : Nat := zzu8 zzin8
example : Nat := zzu8 0
