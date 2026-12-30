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
section
open Lean Parser
macro "zzxce31 " t:ident : command => `(theorem zztce31 : Nat → True := by rintro $t; trivial
  syntax "zzkce31 " : term)
zzxce31 y
example (zzkce31 : Nat) : Nat := zzkce31
end
section
open Lean Parser
namespace ZzNce32
scoped macro "zzxce32 " t:ident : command => `(theorem zztce32 (h : ∃ x : Nat, x = x) : True := by obtain ⟨$t, _⟩ := h; trivial
  syntax "zzkce32 " : term)
zzxce32 y
example (zzkce32 : Nat) : Nat := zzkce32
end ZzNce32
end
section
open Lean Parser
local macro "zzxce33 " t:ident : command => `(theorem zztce33 (h : ∃ x : Nat, x = x) : True := by obtain ⟨$t, _⟩ := h; trivial
  syntax "zzkce33 " : term)
zzxce33 y
example (zzkce33 : Nat) : Nat := zzkce33
end
section
open Lean Parser
macro "zzxce34 " t:ident : command => `(def zzdce34 : Nat := $t
  syntax "zzkce34 " : term)
zzxce34 Nat.zero
example (zzkce34 : Nat) : Nat := zzkce34
end
