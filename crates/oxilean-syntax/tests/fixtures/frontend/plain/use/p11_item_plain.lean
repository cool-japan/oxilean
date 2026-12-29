import Lean
section
open Lean Parser
macro "zzmj" : command => `(syntax "zzkj " term : term)
macro "zzmk" : command => `(syntax "zzkk " ident : term)
end
zzmj
example (zzkj : Nat) : Nat := 0
zzmk
example (zzkk : Nat) : Nat := 0
