import Lean
section
open Lean Elab
def zzTaccc10 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc10" .global; return Lean.mkConst ``True.intro))
def zzdcc10 (_h : Nat := by exact (let f : (_h : zzapcc10 True zzTaccc10) → Nat := fun _ => 1; f)) : Nat := 1
open _root_ renaming autoParam → zzapcc10 in
def zzusecc10 : Nat := zzdcc10
example (zzoldcc10 : Nat) : Nat := zzoldcc10
end
