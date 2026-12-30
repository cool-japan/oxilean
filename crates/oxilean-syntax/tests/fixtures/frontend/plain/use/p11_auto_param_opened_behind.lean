import Lean
section
open Lean Elab
def zzTaccc12 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc12" .global; return Lean.mkConst ``True.intro))
def zzdcc12 (_h : Nat := by exact (let f : (_h : zzapcc12 True zzTaccc12) → Nat := fun _ => 1; f)) : Nat := 1
open _root_ renaming autoParam → zzapcc12
def zzusecc12 : Nat := zzdcc12
example (zzoldcc12 : Nat) : Nat := zzoldcc12
end
