import Lean
section
open Lean Elab
def zzsynca2 : Lean.Term := ⟨Lean.Syntax.missing⟩
def zzqca2 : MacroM Syntax := `(term| $(by_elab do Lean.Parser.addToken "zzoldca2" .global; return Lean.mkConst ``zzsynca2))
example (zzoldca2 : Nat) : Nat := zzoldca2
end
