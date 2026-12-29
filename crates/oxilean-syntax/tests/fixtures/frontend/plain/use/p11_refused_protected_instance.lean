import Lean
section
open Lean Parser
protected instance zzrp10 : Inhabited Nat := ⟨1⟩
syntax (name := zzrp10) "zzkrp10" : term
end
example (zzkrp10 : Nat) : Nat := zzkrp10
