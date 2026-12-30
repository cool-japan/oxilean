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
section
open Lean Elab
def zzTaccc2 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc2" .global; return Lean.mkConst ``True.intro))
namespace autoParam
def zzdcc2 : Nat := 1
end autoParam
def zzusecc2 : Nat := autoParam.zzdcc2
example (zzoldcc2 : Nat) : Nat := zzoldcc2
end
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
section
open Lean Elab
def zzTaccc4 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc4" .global; return Lean.mkConst ``True.intro))
namespace Lean.Elab.Term.TacticMVarKind
def zzdcc4 (_h : Nat := by exact (let f : (_h : autoParam True zzTaccc4) → Nat := fun _ => 1; f)) : Nat := 1
end Lean.Elab.Term.TacticMVarKind
def zzusecc4 : Nat := Lean.Elab.Term.TacticMVarKind.zzdcc4
example (zzoldcc4 : Nat) : Nat := zzoldcc4
end
section
open Lean Elab
def zzTaccc5 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc5" .global; return Lean.mkConst ``True.intro))
macro "zzapcc5" : term => `($(mkIdent `autoParam) True zzTaccc5)
def zzdcc5 (_h : zzapcc5) : Nat := 1
def zzusecc5 : Nat := zzdcc5
example (zzoldcc5 : Nat) : Nat := zzoldcc5
end
section
open Lean Elab
def zzTaccc6 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc6" .global; return Lean.mkConst ``True.intro))
macro "zzapcc6" : term => `($(mkIdent (`_root_ ++ `autoParam)) True zzTaccc6)
def zzdcc6 (_h : zzapcc6) : Nat := 1
def zzusecc6 : Nat := zzdcc6
example (zzoldcc6 : Nat) : Nat := zzoldcc6
end
section
open Lean Elab
def zzTaccc7 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc7" .global; return Lean.mkConst ``True.intro))
macro "zzapcc7 " x:ident : term => `($(mkIdent (`_root_ ++ x.getId)) True zzTaccc7)
def zzdcc7 (_h : zzapcc7 autoParam) : Nat := 1
def zzusecc7 : Nat := zzdcc7
example (zzoldcc7 : Nat) : Nat := zzoldcc7
end
section
open Lean Elab
def zzTaccc8 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc8" .global; return Lean.mkConst ``True.intro))
macro "zzapcc8 " x:ident : term => `($(mkIdent (x.getId ++ `autoParam)) True zzTaccc8)
def zzdcc8 (_h : zzapcc8 _root_) : Nat := 1
def zzusecc8 : Nat := zzdcc8
example (zzoldcc8 : Nat) : Nat := zzoldcc8
end
section
open Lean Elab
def zzTaccc9 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc9" .global; return Lean.mkConst ``True.intro))
section autoParam
def zzdcc9 (_h : autoParam True zzTaccc9) : Nat := 1
end autoParam
def zzusecc9 : Nat := zzdcc9
example (zzoldcc9 : Nat) : Nat := zzoldcc9
end
section
open Lean Elab
def zzTaccc10 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc10" .global; return Lean.mkConst ``True.intro))
def zzdcc10 (_h : Nat := by exact (let f : (_h : zzapcc10 True zzTaccc10) → Nat := fun _ => 1; f)) : Nat := 1
open _root_ renaming autoParam → zzapcc10 in
def zzusecc10 : Nat := zzdcc10
example (zzoldcc10 : Nat) : Nat := zzoldcc10
end
section
open Lean Elab
def zzTaccc11 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc11" .global; return Lean.mkConst ``True.intro))
open _root_ renaming autoParam → zzapcc11
def zzdcc11 (_h : zzapcc11 True zzTaccc11) : Nat := 1
def zzusecc11 : Nat := zzdcc11
example (zzoldcc11 : Nat) : Nat := zzoldcc11
end
section
open Lean Elab
def zzTaccc12 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldcc12" .global; return Lean.mkConst ``True.intro))
def zzdcc12 (_h : Nat := by exact (let f : (_h : zzapcc12 True zzTaccc12) → Nat := fun _ => 1; f)) : Nat := 1
open _root_ renaming autoParam → zzapcc12
def zzusecc12 : Nat := zzdcc12
example (zzoldcc12 : Nat) : Nat := zzoldcc12
end
