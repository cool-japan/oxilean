import Lean
section
open Lean Parser
namespace ZzNce28
scoped syntax "zzoldce28" : term
end ZzNce28
macro "zzxce28 " xs:ident,* : command => `(open $xs*)
zzxce28 ZzNce28
example (zzoldce28 : Nat) : Nat := zzoldce28
end
