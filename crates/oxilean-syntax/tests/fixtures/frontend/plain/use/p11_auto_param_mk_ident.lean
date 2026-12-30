import Lean
section
open Lean Elab
def zzTaccc5 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc5" .global; return Lean.mkConst ``True.intro))
macro "zzapcc5" : term => `($(mkIdent `autoParam) True zzTaccc5)
def zzdcc5 (_h : zzapcc5) : Nat := 1
def zzusecc5 : Nat := zzdcc5
example (zzoldcc5 : Nat) : Nat := zzoldcc5
end
