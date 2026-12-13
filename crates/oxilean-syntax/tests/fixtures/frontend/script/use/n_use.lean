import Mathlib.Util.Superscript
open Mathlib.Tactic
local syntax:arg term:max superscript(term) : term
local syntax:arg term:max subscript(term) : term
#check (2 : Nat)³
#check fun (a : Nat → Nat) => (a)ᵢ
