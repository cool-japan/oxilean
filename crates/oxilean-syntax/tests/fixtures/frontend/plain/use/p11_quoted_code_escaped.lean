import Lean
section
open Lean Elab
def zzsynca1 : Lean.Term := ⟨Lean.Syntax.missing⟩
def zzqca1 : MacroM Lean.Term := `(term| `(term| $$(by_elab do Lean.Parser.addToken "zzoldca1" .global; return Lean.mkConst ``zzsynca1)))
example (zzoldca1 : Nat) : Nat := zzoldca1
end
