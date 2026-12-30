import Lean
section
open Lean Elab
def zzTaccc8 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc8" .global; return Lean.mkConst ``True.intro))
macro "zzapcc8 " x:ident : term => `($(mkIdent (x.getId ++ `autoParam)) True zzTaccc8)
def zzdcc8 (_h : zzapcc8 _root_) : Nat := 1
def zzusecc8 : Nat := zzdcc8
example (zzoldcc8 : Nat) : Nat := zzoldcc8
end
