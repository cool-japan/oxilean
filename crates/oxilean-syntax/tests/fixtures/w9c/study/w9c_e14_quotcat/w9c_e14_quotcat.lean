import Lean
open Lean Elab Term Command Parser
declare_syntax_cat w9op
syntax "plus" : w9op
syntax "times" : w9op
syntax w9op " then " w9op : w9op
syntax "[w9| " w9op " ]" : term
def k01 : MacroM (TSyntax `w9op) := `(w9op| plus)
def k02 (a : TSyntax `w9op) : MacroM (TSyntax `w9op) := `(w9op| $a then times)
def k03 (stx : Syntax) : MacroM Syntax := match stx with
  | `(w9op| $a then $b) => `(w9op| $b then $a)
  | _ => pure stx
def k04 (a : TSyntax `w9op) : MacroM Term := `([w9| $a:w9op ])
def k05 (a : TSyntax `w9op) : MacroM Term := `([w9| $a ])
syntax w9item := num <|> ident
syntax "items! " w9item* : term
def k06 (xs : Array (TSyntax `w9item)) : MacroM Term := `(items! $xs*)
def k07 : MacroM Term := `(items! 1 x 2)
def k08 := (· + ·)
def k09 : MacroM Syntax := `(Lean.Parser.Term.binderIdent| x)
def k10 : MacroM Syntax := `(Parser.Term.doSeq| pure 1)
def k11 : MacroM Syntax := `(w9item| 3)
def k12 : MacroM Syntax := `(Lean.Parser.Command.declId| foo.bar)
declare_syntax_cat w9cmd (behavior := symbol)
syntax "start" ident : w9cmd
syntax "[cmd| " w9cmd " ]" : term
def k13 : MacroM Syntax := `(w9cmd| start x)
def k14 (stx : Syntax) : MacroM Syntax := match stx with
  | `(w9cmd| start $x) => pure x
  | _ => pure stx
declare_syntax_cat w9both (behavior := both)
syntax ident : w9both
syntax "go" : w9both
def k15 : MacroM Syntax := `(w9both| go)
def k16 : MacroM Syntax := `(w9both| other)
def k17 (x : TSyntax `term) : MacroM (TSyntax `doElem) := `(doElem| let y ← $x)
def k18 : MacroM (TSyntax `level) := `(level| u+1)
def k19 : MacroM (TSyntax `prio) := `(prio| high)
def k20 : MacroM (TSyntax `prec) := `(prec| max)
def k21 : MacroM (TSyntax `attr) := `(attr| simp)
def k22 : MacroM (TSyntax `stx) := `(stx| term,*)
def k23 : MacroM (TSyntax `w9op) := `(w9op| $(⟨mkAtom "plus"⟩))
def k24 (a : TSyntax `w9op) : MacroM (TSyntax `w9op) := `(w9op| ($a))
