import Lean
open Lean Elab
syntax (name := zzk) "zzc " term : command
@[macro zzk] def zzF : Macro := fun
  | `(zzc $_) => `(by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkNatLit 1)
  | _ => Macro.throwUnsupported
