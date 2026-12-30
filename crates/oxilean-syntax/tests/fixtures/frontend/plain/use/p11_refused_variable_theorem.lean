import Lean
section
open Lean Parser
variable {β : Type u}
theorem zzrv2.{u} (α : Type u) (a : α) : a = a := rfl
syntax (name := zzrv2) "zzkrv2" : term
end
example (zzkrv2 : Nat) : Nat := zzkrv2
