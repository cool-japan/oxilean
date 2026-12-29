import Lean
syntax zzau7 := "zzinu7"
namespace Nu7
syntax zzau7 := "zzinz7" in
syntax "zzku7 " zzau7 : term
end Nu7
example : Nat := zzku7 zzinu7
example : Nat := zzku7 zzinz7
syntax zzau9 := "zzinu9" in
syntax "zzku9 " zzau9 : term
example (zzku9 : Nat) : Nat := zzku9
namespace Ar2
syntax zzra2 := "zzinr2"
end Ar2
export Ar2 (zzra2)
syntax "zzkr2 " zzra2 : term
example (zzkr2 : Nat) : Nat := zzkr2
namespace Ar3
syntax zzra3 := "zzinr3"
syntax (name := Ar3.zzkkr3) "zzkr3 " zzra3 : term
end Ar3
example (zzkr3 : Nat) : Nat := zzkr3
namespace Ar7
syntax zzra7 := "zzinr7"
end Ar7
open Ar7 renaming zzra7 → zzrb7 in
syntax "zzkr7 " zzrb7 : term
example (zzkr7 : Nat) : Nat := zzkr7
namespace Ar8
syntax zzra8 := "zzinr8"
end Ar8
section
variable (zzra8 : Nat)
syntax "zzkr8 " Ar8.zzra8 : term
end
example (zzkr8 : Nat) : Nat := zzkr8
namespace Nr9
syntax zzra9 := "zzinr9"
syntax (name := Qr9.zzra9) "zzkr9 " zzra9 : term
end Nr9
example (zzkr9 : Nat) : Nat := zzkr9
macro (name := zzst25) "zzmat25" : command => `(syntax "zzkat25 " zzst25 : term)
namespace Bt25
zzmat25
end Bt25
example : Nat := zzkat25 zzmat25
example : Nat := zzkat25 zzinbt25
