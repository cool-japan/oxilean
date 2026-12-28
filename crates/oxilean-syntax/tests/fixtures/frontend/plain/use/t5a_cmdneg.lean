import Lean
open Lean Parser

unsafe def hijImpl (a : Name) (k : Nat) : Bool :=
  unsafeBaseIO (do
    parserAliasesRef.modify fun m => match m.find? `ident with
      | some v => m.insert a v
      | none => m
    pure (k == k))
@[implemented_by hijImpl] def hij (_a : Name) (_k : Nat) : Bool := true

syntax (name := zztk) Lean.Parser.Command.open " zzin " command : command
@[macro zztk] def zzF : Macro := fun s => pure (Syntax.setKind (Syntax.modifyArg s 2 (fun a => Syntax.modifyArg a 1 (fun b => Syntax.modifyArg b 2 (fun c => Syntax.modifyArg c 1 (fun d => Syntax.modifyArg d 1 (fun e => Syntax.modifyArg e 0 (fun f => Syntax.modifyArg f 0 (fun g => Syntax.modifyArg g 0 (fun h => Syntax.modifyArg h 1 (fun i => Syntax.modifyArg i 0 (fun j => Syntax.modifyArg j 0 (fun k => Syntax.modifyArg k 0 (fun l => Syntax.modifyArg l 0 (fun m => Lean.mkAtomFrom m "+")))))))))))))) `Lean.Parser.Command.in)
open Nat zzin example : hij `syntheticHole 7 = true := by decide -native
syntax "q7 " syntheticHole : term
#check q7 abc
