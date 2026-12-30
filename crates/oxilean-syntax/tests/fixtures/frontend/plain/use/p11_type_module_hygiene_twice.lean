module
import Lean
meta import Lean
public import Lean.Hygiene
section
open Lean Parser
macro "zzxce40 " t:ident : command => `(theorem zztce40 (h : ∃ x : Nat, x = x) : True := by obtain ⟨$t, _⟩ := h; trivial
  syntax "zzkce40 " : term)
zzxce40 y
example (zzkce40 : Nat) : Nat := zzkce40
end
