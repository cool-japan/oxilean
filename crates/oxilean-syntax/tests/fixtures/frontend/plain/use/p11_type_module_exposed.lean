module
import Lean
meta import Lean
public meta import Lean.Hygiene
@[expose] public meta section
open Lean Parser
macro "zzxce42 " t:ident : command => `(theorem zztce42 (h : ∃ x : Nat, x = x) : True := by obtain ⟨$t, _⟩ := h; trivial
  syntax "zzkce42 " : term)
zzxce42 y
example (zzkce42 : Nat) : Nat := zzkce42
end
