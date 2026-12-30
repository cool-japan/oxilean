import Lean
section
open Lean Elab
def zzsynca8 : Lean.Term := ⟨Lean.Syntax.missing⟩
def zzqca8 : MacroM Lean.Term := `(term| `(term| $(by_elab do Lean.Parser.addToken "zzoldca8" .global; return Lean.mkConst ``zzsynca8)))
example (zzoldca8 : Nat) : Nat := zzoldca8
end
