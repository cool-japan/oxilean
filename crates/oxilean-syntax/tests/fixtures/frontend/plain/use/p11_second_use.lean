import Lean
syntax zzst1 := "zzinat1"
macro "zzmat1" : command => `(syntax "zzkat1 " zzst1 : term)
namespace Bt1
syntax zzst1 := "zzinbt1"
zzmat1
end Bt1
example : Nat := zzkat1 zzinat1
example : Nat := zzkat1 zzinbt1
