import Lean
open Lean Elab
syntax (name := zzK) "zzk" : command
syntax (name := zzD) "zzd " command : doElem
open TSyntax.Compat in
macro_rules (kind := zzD) | `(doElem| zzd $c) => `(doElem| $c:doElem)
@[macro zzK] def zzF : Macro := fun
  | `(zzk) => `(def zzq : Nat := (← by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkApp2 (.const ``Option.some [.zero]) (.const ``Nat []) (Lean.mkNatLit 1)))
  | _ => Macro.throwUnsupported
def zzuse : Option Nat := do
  zzd zzk
  return 1
example (zzold : Nat) : Nat := zzold
