import Lean
section
open Lean Parser
macro "zzxce10 " s:Lean.Parser.strLit : command => `(syntax $s:str : term)
zzxce10 "zzoldce10"
example (zzoldce10 : Nat) : Nat := zzoldce10
end
