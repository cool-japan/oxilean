import Lean
section
open Lean Parser
variable (x : Nat := (fun _ : Type u => 0) PUnit)
def zzrv17.{u} (α : Type u) : Type u := α
syntax (name := zzrv17) "zzkrv17" : term
end
example (zzkrv17 : Nat) : Nat := zzkrv17
