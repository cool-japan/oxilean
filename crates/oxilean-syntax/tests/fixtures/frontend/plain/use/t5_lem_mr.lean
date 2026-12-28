import Lean
open Lean
syntax (name := zzLem) (priority := default + 1) declModifiers
  group("zzlem " declId ppIndent(declSig) declVal) : command
@[macro zzLem] def expandZzlem : Macro := fun stx =>
  let stx := stx.modifyArg 1 fun stx =>
    let stx := stx.modifyArg 0 (mkAtomFrom · "theorem" (canonical := true))
    stx.setKind ``Parser.Command.theorem
  pure <| stx.setKind ``Parser.Command.declaration
syntax "zzmr " ident : command
macro_rules
  | `(zzmr $n) => `(zzlem $n : 1 = 1 := rfl)
zzmr zzx
notation "zzold" => 5
example (zzold : Nat) : Nat := zzold
