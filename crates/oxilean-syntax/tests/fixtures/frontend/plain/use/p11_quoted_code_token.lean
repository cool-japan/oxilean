import Lean
section
open Lean Elab
def zzstxca7 : Syntax := .missing
def zzqca7 : MacroM Lean.Term := `(term| fun%$(by_elab do Lean.Parser.addToken "zzoldca7" .global; return Lean.mkConst ``zzstxca7) x => x)
example (zzoldca7 : Nat) : Nat := zzoldca7
end
