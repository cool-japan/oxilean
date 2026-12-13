import Lean
open Lean
syntax (name := lcK) "lc_k " term : command
def expandLc : Macro := fun
  | `(command| lc_k $x:num) => `(notation "zzl1" => ($x : Nat))
  | _ => Macro.throwUnsupported
lc_k 1
#check zzl1
section
attribute [local macro lcK] expandLc
lc_k 2
#check zzl1
lc_k "s"
end
lc_k 3
namespace Lc
def expandLc2 : Macro := fun
  | `(command| lc_k $x:ident) => `(notation "zzl2" => ($x : Nat))
  | _ => Macro.throwUnsupported
end Lc
attribute [macro lcK] Lc.expandLc2
lc_k Nat.zero
#check zzl2
lc_k 4
