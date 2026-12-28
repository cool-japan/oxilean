import Lean
open Lean Elab
syntax (name := zztk) "zzt " term : term
@[macro zztk] def zzF : Macro := fun s => pure (Syntax.setKind (Syntax.modifyArg s 1 (fun q => Syntax.setKind q `Lean.Parser.Term.inaccessible)) `Lean.Parser.Term.noImplicitLambda)
def zzuse : Nat := zzt `(by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkNatLit 1)
example (zzold : Nat) : Nat := zzold
