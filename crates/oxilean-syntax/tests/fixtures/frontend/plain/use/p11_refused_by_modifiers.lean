import Lean
section
open Lean Parser
noncomputable initialize Qri1.zzri1 : IO.Ref Nat ← IO.mkRef 0
syntax (name := Qri1.zzri1) "zzkri1" : term
end
example (zzkri1 : Nat) : Nat := zzkri1
section
open Lean Parser
partial initialize Qri2.zzri2 : IO.Ref Nat ← IO.mkRef 0
syntax (name := Qri2.zzri2) "zzkri2" : term
end
example (zzkri2 : Nat) : Nat := zzkri2
section
open Lean Parser
nonrec initialize Qri3.zzri3 : IO.Ref Nat ← IO.mkRef 0
syntax (name := Qri3.zzri3) "zzkri3" : term
end
example (zzkri3 : Nat) : Nat := zzkri3
