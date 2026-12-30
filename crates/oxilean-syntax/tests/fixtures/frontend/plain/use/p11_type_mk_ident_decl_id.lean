import Lean
section
open Lean
macro "zzxce12 " t:ident : command => `(def $(mkIdent (t.getId ++ `b)) : Nat := 1)
zzxce12 zzkce12
example : zzkce12.b = 1 := rfl
end
