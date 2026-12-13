import Lean
open Lean

/-! Definitions of type `Macro` without an attribute, made macros by `attribute [macro k] f`
(step S4e, entry 1 (b)). -/

syntax (name := faK) "fa_k " term : command
def expandFa : Macro := fun
  | `(command| fa_k $x:num) => `(notation "zzg1" => ($x : Nat))
  | _ => Macro.throwUnsupported
attribute [macro faK] expandFa

namespace FaNs
def expandFb : Macro := fun
  | `(command| fa_k $x:ident) => `(notation "zzg2" => ($x : Nat))
  | _ => Macro.throwUnsupported
end FaNs
