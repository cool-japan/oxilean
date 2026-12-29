import Lean
namespace T9
def f : Nat := 1 where zzq : Lean.Parser.Parser := Lean.Parser.symbol "zzv9"
macro "zzt9" : command => `(syntax "zzu9 " f.zzq : term)
end T9
zzt9
example (zzu9 : Nat) : Nat := zzu9
