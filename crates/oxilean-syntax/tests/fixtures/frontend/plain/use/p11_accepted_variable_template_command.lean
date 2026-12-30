import Lean
section
open Lean Parser
macro "zzvrv42" : command => `(variable {β : Type u})
zzvrv42
def zzrv42.{u} (α : Type u) : Type u := α
syntax (name := zzrv42) "zzkrv42" : term
end
example (zzkrv42 : Nat) : Nat := zzkrv42
