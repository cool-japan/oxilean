import Lean
section
open Lean Parser
namespace ZzNce23
scoped syntax "zzoldce23" : term
end ZzNce23
macro "zzxce23 " x:(ident ident) : command => `(open $x)
zzxce23 ZzNce23 ZzNce23
example (zzoldce23 : Nat) : Nat := zzoldce23
end
