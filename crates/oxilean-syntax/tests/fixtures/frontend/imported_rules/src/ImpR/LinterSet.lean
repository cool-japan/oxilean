import Lean

-- `register_linter_set` (`Lean/Linter/Sets.lean`, lines 32-38; step S4g, its hand port
-- `frontend::toolchain_macros`): an elaborator that elaborates
-- `$[$doc?]? meta initialize $name : Lean.Option Bool ← Lean.Linter.registerSet …`, which
-- declares the set's name, so the names `syntax "zzls"` and `syntax "zzlsd"` make in
-- `namespace impRLs` are taken (`mkUnusedBaseName`): the kinds are `impRLs.commandZzls_1` and
-- `impRLs.commandZzlsd_1`. Its initializer is `Lean.Linter.registerSet` with pure arguments
-- (the closed set of `frontend::initializers`): an importer is known.
register_linter_set impRLs.commandZzls := linter.unusedVariables linter.missingDocs
/-- A documented linter set. -/
register_linter_set impRLs.commandZzlsd :=
namespace impRLs
syntax "zzls" : command
syntax "zzlsd" : command
end impRLs
