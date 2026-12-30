import Lean
section
open Lean Parser
noncomputable initialize Qri1.zzri1 : IO.Ref Nat ← IO.mkRef 0
syntax (name := Qri1.zzri1) "zzkri1" : term
end
example (zzkri1 : Nat) : Nat := zzkri1
