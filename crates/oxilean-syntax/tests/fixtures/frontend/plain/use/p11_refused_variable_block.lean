import Lean
section
open Lean Parser
variable {β : Type u}
mutual
inductive zzrv10.{u} (α : Type u) | a (x : α)
inductive zzobrv10.{u} (α : Type u) | b (x : α)
end
syntax (name := zzrv10) "zzkrv10" : term
end
example (zzkrv10 : Nat) : Nat := zzkrv10
