import Lean
syntax zzwa2 := "zzinw2"
macro "zzsm2" : stx => `(stx| zzwa2)
namespace Nw2
syntax zzwa2 := "zzinx2"
syntax "zzkw2 " zzsm2 : term
end Nw2
example : Nat := zzkw2 zzinw2
example : Nat := zzkw2 zzinx2
