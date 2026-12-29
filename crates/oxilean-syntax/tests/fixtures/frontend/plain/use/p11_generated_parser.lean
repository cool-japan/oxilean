import Lean
namespace T3
def f : Nat := 1 where zzq : Lean.Parser.Parser := Lean.Parser.symbol "zzv3"
namespace f
macro "zzt3" : command => `(syntax "zzu3 " zzq : term)
end f
end T3
zzt3
example (zzu3 : Nat) : Nat := zzu3
