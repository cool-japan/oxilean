module
public import Lean
section
open Lean Parser
macro "zzxce36 " t:ident : command => `(theorem zztce36 (h : ∃ x : Nat, x = x) : True := by obtain ⟨$t, _⟩ := h; trivial
  syntax "zzkce36 " : term)
zzxce36 y
example (zzkce36 : Nat) : Nat := zzkce36
macro "zzxce37 " t:ident : command => `(theorem zztce37 : Nat → True := by rintro $t; trivial
  syntax "zzkce37 " : term)
zzxce37 y
example (zzkce37 : Nat) : Nat := zzkce37
end
