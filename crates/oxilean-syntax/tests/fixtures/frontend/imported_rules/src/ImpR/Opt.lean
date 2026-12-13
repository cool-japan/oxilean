import Lean

-- `register_option` (`Lean/Data/Options.lean`, lines 242-256; step S4g, its hand port
-- `frontend::toolchain_macros`): the expansion `initialize impROpt.commandZzopt : Lean.Option Bool
-- ← Lean.Option.register …` declares `impROpt.commandZzopt`, so the name `syntax "zzopt"` makes
-- in `namespace impROpt` is taken (`mkUnusedBaseName`): the kind is `impROpt.commandZzopt_1`.
-- Its initializer is `Lean.Option.register` with pure arguments (the closed set of
-- `frontend::initializers`): an importer is known.
register_option impROpt.commandZzopt : Bool := {
  defValue := false
  descr := "a flag"
}
namespace impROpt
syntax "zzopt" : command
end impROpt
