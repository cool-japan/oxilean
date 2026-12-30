import Lean
section
open Lean Elab
def zzTaccc6 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc6" .global; return Lean.mkConst ``True.intro))
macro "zzapcc6" : term => `($(mkIdent (`_root_ ++ `autoParam)) True zzTaccc6)
def zzdcc6 (_h : zzapcc6) : Nat := 1
def zzusecc6 : Nat := zzdcc6
example (zzoldcc6 : Nat) : Nat := zzoldcc6
end
