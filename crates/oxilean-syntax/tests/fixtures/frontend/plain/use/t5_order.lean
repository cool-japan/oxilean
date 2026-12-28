import Lean
open Lean Elab
syntax (name := zzK) "zzk " term : command
syntax (name := zzW) "zzw " command : term
open TSyntax.Compat in
macro_rules (kind := zzW) | `(zzw $c) => `(id $c)
macro "zzmk" : term => `(zzw zzk `(by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkNatLit 1))
@[macro zzK] def zzF : Macro := fun s => pure (Syntax.setKind (Syntax.modifyArg s 1 (fun q => Syntax.setKind q `Lean.Parser.Term.inaccessible)) `Lean.Parser.Term.noImplicitLambda)
def zzuse : Nat := zzmk
example (zzold : Nat) : Nat := zzold
