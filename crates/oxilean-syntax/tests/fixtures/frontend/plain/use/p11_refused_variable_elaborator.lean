import Lean
section
open Lean Parser
elab "zztrv45" : term => do Elab.Term.levelMVarToParam (.sort (.succ (← Meta.mkFreshLevelMVar)))
variable {β : zztrv45}
def zzrv45.{u_1} (α : Type u_1) : Type u_1 := α
syntax (name := zzrv45) "zzkrv45" : term
end
example (zzkrv45 : Nat) : Nat := zzkrv45
