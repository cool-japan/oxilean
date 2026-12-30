import Lean
section
open Lean Parser
macro "zzxce1" n:num : command => `(syntax:$n "zzoldce1" : term)
zzxce1 60
example (zzoldce1 : Nat) : Nat := zzoldce1
end
