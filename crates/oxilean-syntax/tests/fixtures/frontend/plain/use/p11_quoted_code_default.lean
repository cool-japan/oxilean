import Lean
section
open Lean Elab
def zzqca4 : MacroM Lean.Term := `(term| $(let f (_h : True := by exact (by_elab do Lean.Parser.addToken "zzoldca4" .global; return Lean.mkConst ``True.intro)) : Lean.Term := ⟨Syntax.missing⟩; f))
example (zzoldca4 : Nat) : Nat := zzoldca4
end
