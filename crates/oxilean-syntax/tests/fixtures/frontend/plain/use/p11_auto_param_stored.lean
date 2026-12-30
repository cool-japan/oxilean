import Lean
section
open Lean Elab
def zzTaccc4 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc4" .global; return Lean.mkConst ``True.intro))
namespace Lean.Elab.Term.TacticMVarKind
def zzdcc4 (_h : Nat := by exact (let f : (_h : autoParam True zzTaccc4) → Nat := fun _ => 1; f)) : Nat := 1
end Lean.Elab.Term.TacticMVarKind
def zzusecc4 : Nat := Lean.Elab.Term.TacticMVarKind.zzdcc4
example (zzoldcc4 : Nat) : Nat := zzoldcc4
end
