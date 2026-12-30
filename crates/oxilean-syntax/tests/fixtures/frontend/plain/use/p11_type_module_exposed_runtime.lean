module
import Lean
public import Lean.Hygiene
@[expose] public meta section
open Lean Parser
macro "zzxce51 " t:ident : command => `(theorem zztce51 (h : ∃ x : Nat, x = x) : True := by obtain ⟨$t, _⟩ := h; trivial
  syntax "zzkce51 " : term)
zzxce51 y
example (zzkce51 : Nat) : Nat := zzkce51
end
