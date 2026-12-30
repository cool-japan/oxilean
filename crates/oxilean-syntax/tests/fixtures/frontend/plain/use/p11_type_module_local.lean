module
import Lean
meta import Lean
section
open Lean Parser
local macro "zzxce33 " t:ident : command => `(theorem zztce33 (h : ∃ x : Nat, x = x) : True := by obtain ⟨$t, _⟩ := h; trivial
  syntax "zzkce33 " : term)
zzxce33 y
example (zzkce33 : Nat) : Nat := zzkce33
end
