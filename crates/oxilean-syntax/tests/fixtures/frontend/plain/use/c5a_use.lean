import C5A
open Lean Elab
open TSyntax.Compat in
macro_rules (kind := zzW) | `(zzw $c) => `(id $c)
@[macro zzK] def zzF : Macro := fun
  | `(zzk) => `(by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkConst ``True.intro)
  | _ => Macro.throwUnsupported
def zzuse : Nat := zzd
example (zzold : Nat) : Nat := zzold
