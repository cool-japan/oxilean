import Lean
section
open Lean Elab
def zzarrca5 : Array Lean.Term := #[]
def zzqca5 : MacroM Lean.Term := `(term| [$[$(by_elab do Lean.Parser.addToken "zzoldca5" .global; return Lean.mkConst ``zzarrca5)],*])
example (zzoldca5 : Nat) : Nat := zzoldca5
end
