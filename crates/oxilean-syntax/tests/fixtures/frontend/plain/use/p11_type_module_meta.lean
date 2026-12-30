module
import Lean
meta import Lean
public meta import Lean.Hygiene
public meta section
open Lean Parser
macro "zzxce58 " t:ident : command => `(theorem zztce58 (h : ∃ x : Nat, x = x) : True := by obtain ⟨$t, _⟩ := h; trivial
  syntax "zzkce58 " : term)
zzxce58 y
example (zzkce58 : Nat) : Nat := zzkce58
end
