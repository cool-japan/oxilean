module
import Lean
meta import Lean
public meta import Lean.Hygiene
section
open Lean Parser
attribute [local irreducible] Lean.Elab.Tactic.RCases.instCoeIdentTSyntaxConsSyntaxNodeKindMkStr1Nil_lean
macro "zzxce43 " t:ident : command => `(theorem zztce43 (h : ∃ x : Nat, x = x) : True := by obtain ⟨$t, _⟩ := h; trivial
  syntax "zzkce43 " : term)
zzxce43 y
example (zzkce43 : Nat) : Nat := zzkce43
end
