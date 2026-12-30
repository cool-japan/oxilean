module
import Lean
public meta import Lean.Hygiene
section
open Lean Parser
macro "zzxce38 " t:ident : command => `(theorem zztce38 (h : ∃ x : Nat, x = x) : True := by obtain ⟨$t, _⟩ := h; trivial
  syntax "zzkce38 " : term)
zzxce38 y
example (zzkce38 : Nat) : Nat := zzkce38
macro "zzxce39 " t:ident : command => `(theorem zztce39 : Nat → True := by rintro $t; trivial
  syntax "zzkce39 " : term)
zzxce39 y
example (zzkce39 : Nat) : Nat := zzkce39
end
