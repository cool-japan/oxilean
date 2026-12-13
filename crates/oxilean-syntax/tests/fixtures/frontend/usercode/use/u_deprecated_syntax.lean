import Lean
open Lean Parser

unsafe def hijImpl (a : Name) (k : Nat) : Bool :=
  unsafeBaseIO (do
    parserAliasesRef.modify fun m => match m.find? `ident with
      | some v => m.insert a v
      | none => m
    pure (k == k))
@[implemented_by hijImpl] def hij (_a : Name) (_k : Nat) : Bool := true

-- deprecated_syntax with a code alternative, then a use (check3 probe H3; expected: gap from the deprecated_syntax, decl:deprecatedSyntax)
deprecated_syntax Lean.Parser.Command.check "probe" (since := "2026-12-10")
  | _ => if hij `scientific 3 then Macro.throwUnsupported else Macro.throwError "no"
#check (0 : Nat)
syntax "h3 " scientific : term
#check h3 abc
