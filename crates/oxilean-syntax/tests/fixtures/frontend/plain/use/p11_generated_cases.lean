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
