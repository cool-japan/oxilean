import Lean

-- `register_option` with `@[deprecated]` (`declWithDeprecation`, `Lean/Data/Options.lean`, lines
-- 234-240): the declaration's value names `impRDep.new`, a constant outside the toolchain, so
-- the initializer is not of the closed set (step S4f's argument check): an importer is the gap
-- `HeaderNotKnown` unless a measured answer covers the module.
register_option impRDep.new : Bool := {
  defValue := false
  descr := "new"
}
@[deprecated impRDep.new (since := "2026-01-01")]
register_option impRDep.commandZzdep : Bool := {
  defValue := true
  descr := "old"
}
namespace impRDep
syntax "zzdep" : command
end impRDep
