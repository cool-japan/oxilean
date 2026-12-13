import Lean
open Lean
syntax (name := slfA) "slf_a " term : command
@[macro slfA] def expandSlfA : Macro := fun
  | `(command| slf_a $x:num) => `(notation "zzs1" => ($x : Nat))
  | `(command| slf_a $x:ident) => `(notation "zzs2" => ($x : Nat))
  | _ => Macro.throwUnsupported
slf_a 4
#check zzs1
#check zzs2
slf_a "t"
slf_a Nat.zero
#check zzs2
