import Lean
open Lean
namespace T2
def f : Nat := 1 where zzfn (n : Name) : Ident := mkIdent n
namespace f
end f
end T2
section
open T2.f
macro "zzt2" : command => `(syntax "zzu2 " : $(zzfn `term))
zzt2
end
example (zzu2 : Nat) : Nat := zzu2
namespace T2.f
macro "zzt3" : command => `(syntax "zzu3 " : $(zzfn `term))
zzt3
end T2.f
example (zzu3 : Nat) : Nat := zzu3
