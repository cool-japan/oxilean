import Lean
section
open Lean Elab
def zzTaccc3 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc3" .global; return Lean.mkConst ``True.intro))
section
open _root_ renaming autoParam → zzapcc3
end
def zzdcc3 : Nat := 1
def zzusecc3 : Nat := zzdcc3
example (zzoldcc3 : Nat) : Nat := zzoldcc3
end
