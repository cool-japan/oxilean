import Lean
open Lean

/-! Command macros written as `fun` with quotation-pattern alternatives (step S4e, entry 1 (b)):
every arm declares another notation, so the importers' later commands show which arm ran. -/

syntax (name := fnA) "fn_a " term : command
@[macro fnA] def expandFnA : Macro := fun
  | `(command| fn_a $x:num) => `(notation "zzf1" => ($x : Nat))
  | `(command| fn_a $x:ident) => `(notation "zzf2" => ($x : Nat))
  | _ => Macro.throwUnsupported

syntax (name := fnS) "fn_s" num* : command
@[macro fnS] def expandFnS : Macro := fun
  | `(command| fn_s $x $y $ys*) => `(fn_s $y $ys*)
  | `(command| fn_s $x) => `(fn_a $x)
  | _ => Macro.throwUnsupported

syntax (name := fnD) "fn_d " ident (" with " num)? : command
@[macro fnD] def expandFnD : Macro := fun
  | `(command| fn_d $x $[with $n?]?) => do
    let k := 3
    `(notation "zzd" => ($x : Nat))
  | _ => Macro.throwUnsupported

syntax (name := fnO) "fn_o " ident (" with " num)? : command
@[macro fnO] def expandFnO : Macro := fun
  | `(command| fn_o $x $[with $n?]?) => `(fn_a $x)
  | _ => Macro.throwUnsupported
