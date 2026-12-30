import Lean
section
open Lean Elab
def zzTaccc9 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc9" .global; return Lean.mkConst ``True.intro))
section autoParam
def zzdcc9 (_h : autoParam True zzTaccc9) : Nat := 1
end autoParam
def zzusecc9 : Nat := zzdcc9
example (zzoldcc9 : Nat) : Nat := zzoldcc9
end
