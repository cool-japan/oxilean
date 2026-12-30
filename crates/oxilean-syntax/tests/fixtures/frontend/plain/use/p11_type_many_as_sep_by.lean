import Lean
section
open Lean Parser
macro "zzxce29 " n:ident xs:term:max* : command => `(def $n : List Nat := [$xs,*])
zzxce29 zzdce29 1 2
example : zzdce29 = [1, 2] := rfl
end
