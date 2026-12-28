import Lean
open Lean Elab Parser
syntax (name := zzk) "zzc " term : command
@[macro zzk] def zzF : Macro := fun s => pure (Syntax.setKind (Syntax.modifyArg s 1 (fun q => Syntax.setKind q `Lean.Parser.Term.inaccessible)) `Lean.Parser.Term.noImplicitLambda)
@[term_parser] def zzp : Parser := leadingNode `zzk maxPrec ("zzt " >> termParser)
def zzuse : Nat := zzt `(by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkNatLit 1)
example (zzold : Nat) : Nat := zzold
