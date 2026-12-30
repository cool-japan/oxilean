import Lean
section
open Lean Parser
namespace ZzNce4
scoped syntax "zzoldce4" : term
end ZzNce4
macro "zzxce4 " xs:ident* : command => `(open $xs*)
zzxce4 ZzNce4
example (zzoldce4 : Nat) : Nat := zzoldce4
end
