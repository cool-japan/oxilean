import Lean
section
open Lean Elab
def zzTaccc2 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc2" .global; return Lean.mkConst ``True.intro))
namespace autoParam
def zzdcc2 : Nat := 1
end autoParam
def zzusecc2 : Nat := autoParam.zzdcc2
example (zzoldcc2 : Nat) : Nat := zzoldcc2
end
