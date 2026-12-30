import Lean
section
open Lean Parser
macro "zzxce3" ts:ident* : command => `(variable ($ts* : Nat))
zzxce3 zzace3 zzbce3
example : Nat := zzace3 + zzbce3
end
