import Lean
section
open Lean Parser
variable {β : Type u}
instance zzrv3.{u} (α : Type u) : Inhabited (Option α) := ⟨none⟩
syntax (name := zzrv3) "zzkrv3" : term
end
example (zzkrv3 : Nat) : Nat := zzkrv3
