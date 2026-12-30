import Lean
section
open Lean Parser
macro "zzxce11" x:(ppSpace ident) : command => `(def $x : Nat := 1)
zzxce11 zzdce11
example : zzdce11 = 1 := rfl
end
