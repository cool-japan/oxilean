import Lean
import Q7B
namespace N
macro (name := X.d) "zzk5" : command => `(notation "zzold5" => 0)
zzk5
macro (name := X.c) "zzk4" : command => `(notation "zzold4" => 0)
zzk4
end N
example (zzold5 : Nat) : Nat := zzold5
example (zzold4 : Nat) : Nat := zzold4
namespace B
zzm2
zzm1
zzm3
end B
example : Nat := zzk2 zzinp
example : Nat := zzk2 zzinb
example : Nat := zzk1 zzina
example : Nat := zzk1 zzinb
example : Nat := zzk3 zzinl
example : Nat := zzk3 zzinb
