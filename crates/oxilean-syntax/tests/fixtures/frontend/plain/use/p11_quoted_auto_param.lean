import Lean
section
open Lean Elab
def zzTacca10 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldca10" .global; return Lean.mkConst ``True.intro))
def zzqca10 : MacroM Lean.Term := `(term| $(let f : (_h : autoParam True zzTacca10) → Lean.Term := fun _ => ⟨Syntax.missing⟩; f))
example (zzoldca10 : Nat) : Nat := zzoldca10
end
