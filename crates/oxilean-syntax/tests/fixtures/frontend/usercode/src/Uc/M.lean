import Lean
/-! Probe module: every channel by which code imported from a module can reach the parser state
of an importer. Each channel adds its own token / changes its own alias, so that the importer
can observe each one separately. -/
open Lean Elab Command Parser

namespace Uc

/-- T1: an initializer writing the builtin token table (read by `ParserExtension.mkInitial`). -/
initialize builtinTokenTable.modify (·.insert "uctkInit" "uctkInit")

/-- T1: a user persistent extension whose `addImportedFn` writes process-wide parser tables. -/
initialize ucExt : PersistentEnvExtension Unit Unit Unit ←
  registerPersistentEnvExtension {
    mkInitial := pure ()
    addImportedFn := fun _ => do
      builtinTokenTable.modify (·.insert "uctkImp" "uctkImp")
      parserAliasesRef.modify (·.insert `str (.const ident))
      pure ()
    addEntryFn := fun _ _ => ()
    exportEntriesFn := fun _ => #[]
  }

/-- T2: an attribute registered outside the toolchain whose `add` adds a token. -/
initialize registerBuiltinAttribute {
  name := `uc_tk
  descr := "probe: adds the token uctkAttr"
  add := fun _ _ kind => addToken "uctkAttr" kind
}

/-- T2: a deriving handler that elaborates a `syntax` command. -/
class UcClass (α : Type) : Prop where

initialize registerDerivingHandler ``UcClass fun _ => do
  elabCommand (← `(syntax "uctkDeriv" : term))
  return true

/-- T3: a linter that, at `#print "uc_go"`, adds a token to the environment, replaces the value
of the existing alias `num` in the process-wide table, then tries `registerAlias`. -/
initialize addLinter {
  name := `Uc.lint
  run := fun stx => do
    if stx.isOfKind ``Lean.Parser.Command.print then
      liftCoreM (addToken "uctkLint" .global)
      parserAliasesRef.modify (·.insert `num (.const ident))
      registerAlias `ucLintAlias `Uc.lint (.const ident)
}

end Uc
