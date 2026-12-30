import Lean
section
open Lean Parser
macro "zzxce15" a:attr : command => `(@[$a] syntax "zzoldce15" : term)
zzxce15 inherit_doc
example (zzoldce15 : Nat) : Nat := zzoldce15
end
