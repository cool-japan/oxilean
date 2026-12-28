import Lean
open Lean Elab Parser
section
@[local term_parser] def zzp : Parser := leadingNode `Lean.Parser.Term.noImplicitLambda maxPrec ("zzt " >> nodeWithAntiquot "zzk" `zzk termParser)
macro "zzmk" : term => `(zzt 5)
end
syntax (name := zzk) "zzc " term : command
@[macro zzk] def zzF : Macro := fun
  | `(zzc $_) => `(by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkNatLit 1)
  | _ => Macro.throwUnsupported
def zzuse : Nat := zzmk
example (zzold : Nat) : Nat := zzold
