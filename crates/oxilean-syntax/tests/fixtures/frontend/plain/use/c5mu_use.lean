import C5M1
import C5MU
open Lean Elab
def zzuse : Nat := zzmk
example (zzold : Nat) : Nat := zzold
open TSyntax.Compat in
macro_rules (kind := zzW) | `(zzw $c) => `(id $c)
@[macro Lean.Parser.Command.synth] def zzF2 : Macro := fun
  | `(#synth $_) => `(by_elab do Lean.Parser.addToken "zzoldb" .global; return Lean.mkNatLit 1)
  | _ => Macro.throwUnsupported
def zzuseb : Nat := zzmkb
example (zzoldb : Nat) : Nat := zzoldb
