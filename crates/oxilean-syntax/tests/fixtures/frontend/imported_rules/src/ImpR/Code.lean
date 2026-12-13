import Lean
open Lean

/-! Command macros written as Lean code from the closed set of `macro_code.rs` (the shape of
Mathlib's `lemma` / `expandLemma`), and ones outside the set. -/

namespace ImpR.Sc
scoped syntax "zzsc" : command
end ImpR.Sc

syntax (name := myLemma) declModifiers group("my_lemma " declId ppIndent(declSig) declVal) : command
@[macro myLemma] def expandMyLemma : Macro := fun stx =>
  let stx := stx.modifyArg 1 fun stx =>
    let stx := stx.modifyArg 0 (mkAtomFrom · "theorem" (canonical := true))
    stx.setKind ``Parser.Command.theorem
  pure <| stx.setKind ``Parser.Command.declaration

syntax (name := myNs) "my_ns " ident : command
@[macro myNs] def expandMyNs : Macro := fun stx =>
  let stx := stx.modifyArg 0x0 (mkAtomFrom · "namespace")
  pure <| stx.setKind ``Parser.Command.namespace

syntax (name := myEnd) "my_end" (ppSpace ident)? : command
@[macro myEnd] def expandMyEnd : Macro := fun stx =>
  let stx := stx.modifyArg 7 (fun _ => stx)
  let stx := stx.modifyArg 0 (mkAtomFrom · "end")
  pure $ stx.setKind ``Parser.Command.end

syntax (name := myThrow) "my_throw" : command
@[macro myThrow] def expandMyThrow : Macro := fun _ => Macro.throwUnsupported

syntax (name := myDo) "my_do" : command
@[macro myDo] def expandMyDo : Macro := fun stx => do
  return stx.setKind ``Parser.Command.eoi
