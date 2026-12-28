import Lean
open Lean Elab
syntax (name := zzt) "zztac" : tactic
def zzF : Macro := fun
  | `(tactic| zztac) => `(tactic| run_tac do Lean.Parser.addToken "zzold" .global)
  | _ => Macro.throwUnsupported
attribute [local macro zzt] zzF
def zzuse : Nat := by zztac; exact 1
example (zzold : Nat) : Nat := zzold
