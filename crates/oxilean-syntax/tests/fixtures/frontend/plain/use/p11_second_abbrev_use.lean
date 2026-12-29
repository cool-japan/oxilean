import Lean
syntax zzwa5 := "zzinw5"
macro "zzma5 " x:ident : command => `(syntax $x:ident := zzwa5)
namespace Nw5
syntax zzwa5 := "zzinx5"
zzma5 zzwb5
end Nw5
syntax "zzkw5 " Nw5.zzwb5 : term
example : Nat := zzkw5 zzinw5
example : Nat := zzkw5 zzinx5
