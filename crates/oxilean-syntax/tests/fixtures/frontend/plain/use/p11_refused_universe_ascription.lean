import Lean
section
open Lean Parser
def zzru19.{u} (n : Nat) : Nat := (n : (fun _ : Type u → Nat => Nat) (fun _ => 0))
syntax (name := zzru19) "zzkru19" : term
end
example (zzkru19 : Nat) : Nat := zzkru19
