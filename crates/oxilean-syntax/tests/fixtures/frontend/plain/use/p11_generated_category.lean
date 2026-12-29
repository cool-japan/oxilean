import Lean
namespace T4
def f : Nat := 1 where term : Lean.Parser.Parser := Lean.Parser.symbol "zzv4"
namespace f
macro "zzt4" : command => `(syntax "zzu4 " term : term)
end f
end T4
zzt4
example : Nat := zzu4 0
