module
import Lean
meta import Lean
section
open Lean Parser
macro "zzxce30 " t:ident : command => `(theorem zztce30 (h : ∃ x : Nat, x = x) : True := by obtain ⟨$t, _⟩ := h; trivial
  syntax "zzkce30 " : term)
zzxce30 y
example (zzkce30 : Nat) : Nat := zzkce30
end
