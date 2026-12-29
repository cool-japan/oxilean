import Lean
syntax zzst3 := "zzinat3"
macro "zzmat3" : command => `(syntax "zzkat3 " zzst3 : term)
namespace Bt3
syntax zzst3 := "zzinbt3"
end Bt3
open Bt3 in
zzmat3
example (zzkat3 : Nat) : Nat := zzkat3
