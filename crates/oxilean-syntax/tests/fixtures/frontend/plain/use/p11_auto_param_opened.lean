import Lean
section
open Lean Elab
def zzTaccc11 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc11" .global; return Lean.mkConst ``True.intro))
open _root_ renaming autoParam → zzapcc11
def zzdcc11 (_h : zzapcc11 True zzTaccc11) : Nat := 1
def zzusecc11 : Nat := zzdcc11
example (zzoldcc11 : Nat) : Nat := zzoldcc11
end
