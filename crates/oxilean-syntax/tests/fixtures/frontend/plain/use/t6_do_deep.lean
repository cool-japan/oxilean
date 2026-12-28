import Lean
open Lean Elab
syntax (name := zzK) "zzk " term : command
syntax (name := zzD) "zzd " command : doElem
open TSyntax.Compat in
macro_rules (kind := zzD) | `(doElem| zzd $c) => `(doElem| $c:doElem)
@[macro zzK] def zzF : Macro := fun s => pure (Syntax.setKind (Syntax.modifyArg s 1 (fun a => Syntax.modifyArg a 1 (fun b => Syntax.modifyArg b 1 (fun c => Syntax.modifyArg c 0 (fun d => Syntax.setKind d ``Lean.Parser.Term.noImplicitLambda))))) ``Lean.Parser.Command.declaration)
def zzuse : Option Nat := do
  zzd zzk (← `(by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkApp2 (.const ``Option.some [.zero]) (.const ``Nat []) (Lean.mkNatLit 1)))
  return 1
example (zzold : Nat) : Nat := zzold
