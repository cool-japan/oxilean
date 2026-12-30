import Lean
section
open Lean Parser
namespace ZzNce17
scoped syntax "zzoldce17" : term
end ZzNce17
macro "zzxce17 " xs:term* : command => `(open $xs*)
zzxce17 ZzNce17
example (zzoldce17 : Nat) : Nat := zzoldce17
end
