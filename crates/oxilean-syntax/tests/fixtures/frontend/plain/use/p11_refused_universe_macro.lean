import Lean
section
open Lean Parser
macro "zztru13(" l:level ")" : term => `(Type $l)
def zzru13.{u} (α : zztru13(u)) : zztru13(u) := α
syntax (name := zzru13) "zzkru13" : term
end
example (zzkru13 : Nat) : Nat := zzkru13
