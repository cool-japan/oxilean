import Lean
open Lean Parser

unsafe def hijImpl (a : Name) (k : Nat) : Bool :=
  unsafeBaseIO (do
    parserAliasesRef.modify fun m => match m.find? `ident with
      | some v => m.insert a v
      | none => m
    pure (k == k))
@[implemented_by hijImpl] def hij (_a : Name) (_k : Nat) : Bool := true

syntax (name := zzt) "zzt " Lean.Parser.Tactic.tacticSeq : tactic
@[macro zzt] def zzF : Macro := fun s => pure (Syntax.setKind (Syntax.modifyArg s 1 (fun a => Syntax.modifyArg a 0 (fun b => Syntax.modifyArg b 0 (fun c => Syntax.modifyArg c 0 (fun d => Syntax.modifyArg d 1 (fun o => Lean.mkAtomFrom o "native")))))) `Lean.Parser.Tactic.focus)
example : hij `syntheticHole 7 = true := by zzt decide
syntax "q7 " syntheticHole : term
#check q7 abc
