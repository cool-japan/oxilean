import Lean
section
open Lean Parser
partial initialize Qri2.zzri2 : IO.Ref Nat ← IO.mkRef 0
syntax (name := Qri2.zzri2) "zzkri2" : term
end
example (zzkri2 : Nat) : Nat := zzkri2
