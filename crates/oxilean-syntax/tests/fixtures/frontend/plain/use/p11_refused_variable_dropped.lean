import Lean
section
open Lean Parser
macro "zztrv32 " l:ident : term => `(Nat)
variable (x : zztrv32 u)
def zzrv32.{u} (α : Type u) : Type u := α
syntax (name := zzrv32) "zzkrv32" : term
end
example (zzkrv32 : Nat) : Nat := zzkrv32
