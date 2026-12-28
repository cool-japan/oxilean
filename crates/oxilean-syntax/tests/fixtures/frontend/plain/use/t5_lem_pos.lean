import Lean
open Lean
syntax (name := zzLem) (priority := default + 1) declModifiers
  group("zzlem " declId ppIndent(declSig) declVal) : command
@[macro zzLem] def expandZzlem : Macro := fun stx =>
  let stx := stx.modifyArg 1 fun stx =>
    let stx := stx.modifyArg 0 (mkAtomFrom · "theorem" (canonical := true))
    stx.setKind ``Parser.Command.theorem
  pure <| stx.setKind ``Parser.Command.declaration
mutual
zzlem zzm1 : 1 = 1 := rfl
zzlem zzm2 : 2 = 2 := rfl
end
open Nat in
zzlem zzo : succ 1 = 2 := rfl
namespace ZzN
zzlem zzn : 1 = 1 := by
  rfl
zzlem Zz.dotted : 1 = 1 := rfl
end ZzN
set_option maxRecDepth 1000 in open Nat in
zzlem zzp : succ 1 = 2 := rfl
notation "zzold" => 5
example (zzold : Nat) : Nat := zzold
