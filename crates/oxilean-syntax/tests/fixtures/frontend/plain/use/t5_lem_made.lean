import Lean
open Lean
syntax (name := zzLem) (priority := default + 1) declModifiers
  group("zzlem " declId ppIndent(declSig) declVal) : command
@[macro zzLem] def expandZzlem : Macro := fun stx =>
  let stx := stx.modifyArg 1 fun stx =>
    let stx := stx.modifyArg 0 (mkAtomFrom · "theorem" (canonical := true))
    stx.setKind ``Parser.Command.theorem
  pure <| stx.setKind ``Parser.Command.declaration
macro "zzmk " n:ident : command => `(zzlem $n : 1 = 1 := by have h : 1 = 1 := rfl; exact h)
zzmk zzx
notation "zzold" => 5
example (zzold : Nat) : Nat := zzold
