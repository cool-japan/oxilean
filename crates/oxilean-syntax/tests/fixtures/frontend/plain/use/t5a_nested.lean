import Lean
open Lean Elab
syntax (name := zzbk) "zzb " term : command
@[macro zzbk] def zzB : Macro := fun s => pure (Syntax.setKind (Syntax.modifyArg s 1 (fun q => Syntax.setKind q `Lean.Parser.Term.inaccessible)) `Lean.Parser.Term.noImplicitLambda)
syntax (name := zztk) Lean.Parser.Command.open " zzin " command : command
@[macro zztk] def zzF : Macro := fun s => pure (Syntax.setKind (Syntax.modifyArg s 2 (fun a => Syntax.modifyArg a 1 (fun b => Syntax.modifyArg b 2 (fun c => Syntax.modifyArg c 1 (fun d => Syntax.setKind d `zzbk))))) `Lean.Parser.Command.in)
open Nat zzin example : Nat := no_implicit_lambda% `(by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkNatLit 1)
example (zzold : Nat) : Nat := zzold
