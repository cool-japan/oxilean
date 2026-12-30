import Lean
section
open Lean Parser
set_option autoImplicit false
elab "zztbrv46" : term => do Elab.Term.levelMVarToParam (.sort (.succ (← Meta.mkFreshLevelMVar)))
variable {β : zztbrv46}
def zzrv46.{u_1} (α : Type u_1) : Type u_1 := α
syntax (name := zzrv46) "zzkrv46" : term
end
example (zzkrv46 : Nat) : Nat := zzkrv46
