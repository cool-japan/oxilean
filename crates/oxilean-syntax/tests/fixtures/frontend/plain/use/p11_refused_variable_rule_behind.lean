import Lean
section
open Lean Parser
variable (γ : List u)
macro_rules | `(List $x:ident) => `(Type $x:ident)
def zzrv28.{u} (α : Type u) : Type u := α
syntax (name := zzrv28) "zzkrv28" : term
end
example (zzkrv28 : Nat) : Nat := zzkrv28
