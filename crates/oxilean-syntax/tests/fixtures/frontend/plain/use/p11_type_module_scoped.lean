module
import Lean
meta import Lean
section
open Lean Parser
namespace ZzNce32
scoped macro "zzxce32 " t:ident : command => `(theorem zztce32 (h : ∃ x : Nat, x = x) : True := by obtain ⟨$t, _⟩ := h; trivial
  syntax "zzkce32 " : term)
zzxce32 y
example (zzkce32 : Nat) : Nat := zzkce32
end ZzNce32
end
