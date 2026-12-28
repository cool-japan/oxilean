import D6A
open Lean Elab
open TSyntax.Compat in
macro_rules (kind := zzD) | `(doElem| zzd $c) => `(doElem| $c:doElem)
@[macro zzK] def zzF : Macro := fun
  | `(zzk) => `(def zzq : Nat := (← by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkApp2 (.const ``Option.some [.zero]) (.const ``Nat []) (Lean.mkNatLit 1)))
  | _ => Macro.throwUnsupported
def zzuse : Nat := zzdo
example (zzold : Nat) : Nat := zzold
