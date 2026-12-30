import Lean
section
open Lean Elab
def zzsynca3 : Lean.Term := ⟨Lean.Syntax.missing⟩
def zzqca3 : MacroM Lean.Command := `(def zzzca3 : Nat := $(by_elab do Lean.Parser.addToken "zzoldca3" .global; return Lean.mkConst ``zzsynca3))
example (zzoldca3 : Nat) : Nat := zzoldca3
end
