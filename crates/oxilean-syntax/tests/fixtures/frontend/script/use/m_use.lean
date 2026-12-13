module
public import Mathlib.Util.Superscript
open Mathlib.Tactic
local syntax:arg term:max superscript(term) : term
#check (2 : Nat)³
