import Lean
namespace T2
def f : Nat := mkIdent where mkIdent : Nat := 1
namespace f
open Lean in
macro "zzt2" : command => `(syntax "zzu2 " : $(mkIdent `term))
zzt2
end f
end T2
example (zzu2 : Nat) : Nat := zzu2
