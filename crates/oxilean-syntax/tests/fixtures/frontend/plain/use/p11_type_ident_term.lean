import Lean
section
open Lean Parser
macro "zzxce2" t:ident : command => `(def zzdce2 : Nat := $t)
zzxce2 Nat.zero
example : zzdce2 = 0 := rfl
end
