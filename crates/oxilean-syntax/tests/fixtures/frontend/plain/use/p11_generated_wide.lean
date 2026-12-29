import Lean
namespace N1
syntax casesOn := "zzin1"
inductive T where
  | a
namespace T
macro "zzm1" : command => `(syntax "zzk1 " casesOn : term)
end T
end N1
zzm1
example (zzk1 : Nat) : Nat := zzk1
namespace N2
syntax ext := "zzin2"
@[ext] structure S where
  x : Nat
macro "zzm2" : command => `(syntax "zzk2 " ext : term)
namespace S
macro "zzm3" : command => `(syntax "zzk3 " ext : term)
end S
end N2
zzm2
example (zzk2 : Nat) : Nat := zzk2
zzm3
example (zzk3 : Nat) : Nat := zzk3
