import Lean
section
open Lean Parser
variable {β : Type u}
def zzrv1.{u} (α : Type u) : Type u := α
syntax (name := zzrv1) "zzkrv1" : term
end
example (zzkrv1 : Nat) : Nat := zzkrv1
