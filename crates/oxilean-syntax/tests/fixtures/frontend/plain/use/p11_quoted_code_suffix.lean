import Lean
section
open Lean Elab
def zzarrca6 : Array Lean.Term := #[]
def zzqca6 : MacroM Lean.Term := `(term| [$(by_elab do Lean.Parser.addToken "zzoldca6" .global; return Lean.mkConst ``zzarrca6),*])
example (zzoldca6 : Nat) : Nat := zzoldca6
end
