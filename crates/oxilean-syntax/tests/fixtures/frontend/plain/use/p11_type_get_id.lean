import Lean
section
open Lean
macro "zzxce19 " t:term : command => `(syntax (name := $(mkIdent t.getId)) "zzoldce19" : term)
zzxce19 zzk
example (zzoldce19 : Nat) : Nat := zzoldce19
end
