import Lean
section
open Lean Elab
def zzTaccc1 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc1" .global; return Lean.mkConst ``True.intro))
section autoParam
def zzdcc1 : Nat := 1
end autoParam
def zzusecc1 : Nat := zzdcc1
example (zzoldcc1 : Nat) : Nat := zzoldcc1
end
