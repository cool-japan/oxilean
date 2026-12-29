import Lean
namespace At5
syntax zzst5 := "zzinat5"
macro "zzmat5" : command => `(syntax "zzkat5 " zzst5 : term)
end At5
namespace Bt5
syntax At5.zzst5 := "zzinbt5"
zzmat5
end Bt5
example : Nat := zzkat5 zzinat5
example : Nat := zzkat5 zzinbt5
