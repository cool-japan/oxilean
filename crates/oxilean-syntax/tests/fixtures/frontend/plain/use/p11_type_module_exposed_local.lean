module
import Lean
meta import Lean
public meta import Lean.Hygiene
@[expose] public meta section
open Lean Parser
local macro "zzxce57 " t:ident : command => `(theorem zztce57 (h : ∃ x : Nat, x = x) : True := by obtain ⟨$t, _⟩ := h; trivial
  syntax "zzkce57 " : term)
zzxce57 y
example (zzkce57 : Nat) : Nat := zzkce57
end
