import Lean
open Lean
namespace T2
def f : Nat := 1 where zzfn (n : Name) : Ident := mkIdent n
namespace f
end f
end T2
namespace T2.f
macro "zzt3" : command => `(syntax "zzu3 " : $(zzfn `term))
zzt3
end T2.f
example (zzu3 : Nat) : Nat := zzu3
