import Lean
section
open Lean Parser
nonrec initialize Qri3.zzri3 : IO.Ref Nat ← IO.mkRef 0
syntax (name := Qri3.zzri3) "zzkri3" : term
end
example (zzkri3 : Nat) : Nat := zzkri3
