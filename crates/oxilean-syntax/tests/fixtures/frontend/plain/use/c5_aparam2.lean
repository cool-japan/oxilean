import Lean
open Lean Elab
def zzTac : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkConst ``True.intro))
syntax (name := zzD) "zzdef " Lean.Parser.Command.declId : command
@[macro zzD] def zzG : Macro := fun
  | `(zzdef $x:declId) => `(def $x:declId (_h : autoParam True zzTac) : Nat := 1)
  | _ => Macro.throwUnsupported
namespace Lean.Elab.Term.TacticMVarKind
zzdef zzd
end Lean.Elab.Term.TacticMVarKind
def zzuse : Nat := Lean.Elab.Term.TacticMVarKind.zzd
example (zzold : Nat) : Nat := zzold
