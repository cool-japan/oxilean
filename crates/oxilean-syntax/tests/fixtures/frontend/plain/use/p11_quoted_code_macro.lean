import Lean
section
open Lean Elab
def zzsynca9 : Lean.Term := ⟨Lean.Syntax.missing⟩
macro "zzmkca9" : term => `(`(term| $$(by_elab do Lean.Parser.addToken "zzoldca9" .global; return Lean.mkConst ``zzsynca9)))
def zzqca9 : MacroM Syntax := zzmkca9
example (zzoldca9 : Nat) : Nat := zzoldca9
end
