import Lean
macro (name := zzst2) "zzmat2" : command => `(syntax "zzkat2 " zzst2 : term)
namespace Bt2
syntax zzst2 := "zzinbt2"
zzmat2
end Bt2
example : Nat := zzkat2 zzmat2
example : Nat := zzkat2 zzinbt2
