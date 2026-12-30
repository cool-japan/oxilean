import Lean
section
open Lean Elab
def zzTaccc7 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc7" .global; return Lean.mkConst ``True.intro))
macro "zzapcc7 " x:ident : term => `($(mkIdent (`_root_ ++ x.getId)) True zzTaccc7)
def zzdcc7 (_h : zzapcc7 autoParam) : Nat := 1
def zzusecc7 : Nat := zzdcc7
example (zzoldcc7 : Nat) : Nat := zzoldcc7
end
