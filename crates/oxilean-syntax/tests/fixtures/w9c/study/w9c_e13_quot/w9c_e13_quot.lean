import Lean
open Lean Elab Term Command Meta
def q01 : MacroM Syntax := `(1 + 2)
def q02 (x : Term) : MacroM Term := `($x + 1)
def q03 (x : Term) : MacroM Term := `($x:term + 1)
def q04 (x : TSyntax `ident) : MacroM Command := `(def $x := 1)
def q05 : MacroM (TSyntax `tactic) := `(tactic| simp)
def q06 (t : TSyntax `tactic) : MacroM (TSyntax `tactic) := `(tactic| ($t; rfl))
def q07 (xs : Array Term) : MacroM Term := `([$xs,*])
def q08 (xs : Array Term) : MacroM Term := `(f $xs*)
def q09 (x? : Option Term) : MacroM Term := `(foo $[$x?]?)
def q10 (xs : Array Ident) (ys : Array Term) : MacroM Term := `(fun $[$xs]* => 0)
def q11 (x : Term) : MacroM Term := `($(x) + $(⟨x.raw⟩))
def q12 : MacroM Term := `(fun $_ => 0)
def q13 (stx : Syntax) : MacroM Syntax := match stx with
  | `($a + $b) => `($b + $a)
  | `($_) => pure stx
def q14 (stx : Syntax) : Option Syntax := match stx with
  | `(fun $x:ident => $b) => some b
  | _ => none
def q15 (stx : Syntax) : MacroM Syntax := match stx with
  | `(tactic| exact%$tk $e) => `(tactic| apply%$tk $e)
  | _ => pure stx
def q16 (x : Term) : MacroM Term := `(`($$x + 1))
def q17 (x : Term) : MacroM Command := `(command| def foo := $x)
def q18 (xs : Array (TSyntax `tactic)) : MacroM (TSyntax `tactic) := `(tactic| · $[$xs]*)
def q19 (xs : Syntax.TSepArray `tactic ";") : MacroM (TSyntax `tactic) := `(tactic| ($xs;*))
def q20 (x : Term) (y : Term) : MacroM Term := `(($x, $y))
def q21 (x : Term) : MacroM Term := `($x |>.foo)
def q22 (x : Term) : MacroM Term := `($x.1)
def q23 (n : TSyntax `num) : MacroM Term := `($n:num)
def q24 (s : TSyntax `str) : MacroM Term := `(f $s:str)
def q25 (x : Ident) : MacroM Term := `($x:ident)
def q26 (stx : Syntax) : Bool := match stx with
  | `(f $args*) => args.size > 0
  | _ => false
def q27 (x? : Option (TSyntax `term)) : MacroM Term := `(g $(x?.getD (← `(0))))
def q28 (xs : Array Term) : MacroM Term := `(#[$[xs],*])
def q29 (b : Term) : MacroM Term := `(if $b then 1 else 0)
def q30 (stx : Syntax) : MacroM Syntax := match stx with
  | `(do $[$elems]*) => pure stx
  | _ => pure stx
def q31 (x : Term) : MacroM Term := `(by exact $x)
def q32 (x : Term) : MacroM Term := `(⟨$x, $x⟩)
def q33 (x : Term) : MacroM Term := `({ a := $x })
def q34 (x : TSyntax `Lean.Parser.Term.structInstField) : MacroM Term := `({ $x:structInstField })
def q35 : MacroM Term := `(f $(quote 1))
def q36 (x : Term) : MacroM Term := `(($x : Nat))
def q37 (stx : Syntax) : MacroM Syntax := match stx with
  | `($f $a $b) => `($f $b $a)
  | _ => pure stx
def q38 (stx : Syntax) : MacroM Syntax := match stx with
  | `($x:ident) => pure x
  | `($n:num) => pure n
  | _ => pure stx
def q39 (stx : Syntax) : MacroM Syntax := match stx with
  | `([$xs,*]) => `([$xs,*, 0])
  | _ => pure stx
def q40 (x : Term) : MacroM Term := `($x $x $x)
