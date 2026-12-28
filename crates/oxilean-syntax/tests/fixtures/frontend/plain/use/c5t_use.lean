import C5T
open Lean Elab
open TSyntax.Compat in
macro_rules (kind := zzW) | `(zzw $c) => `(id $c)
@[macro Lean.Parser.Command.synth] def zzF : Macro := fun
  | `(#synth $_) => `(by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkConst ``True.intro)
  | _ => Macro.throwUnsupported
def zzuse : Nat := zzd
example (zzold : Nat) : Nat := zzold
