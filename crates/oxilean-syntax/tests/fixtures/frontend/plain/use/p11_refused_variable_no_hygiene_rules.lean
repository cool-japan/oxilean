import Lean
section
open Lean Parser
syntax "zztbrv31" : term
set_option hygiene false in
macro_rules | `(zztbrv31) => `(Type u)
variable (x : zztbrv31)
def zzrv31.{u} (α : Type u) : Type u := α
syntax (name := zzrv31) "zzkrv31" : term
end
example (zzkrv31 : Nat) : Nat := zzkrv31
