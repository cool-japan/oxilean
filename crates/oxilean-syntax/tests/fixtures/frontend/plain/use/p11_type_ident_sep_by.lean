import Lean
section
open Lean Parser
macro "zzxce5 " n:ident xs:ident,* : command => `(def $n : List Nat := [$xs,*])
zzxce5 zzdce5 Nat.zero, Nat.zero
example : zzdce5 = [0, 0] := rfl
end
