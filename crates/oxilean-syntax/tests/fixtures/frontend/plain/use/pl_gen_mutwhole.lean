-- Eighth run, finding A-H6a, the control: the whole namespace `Lsp` is common to the block, so
-- the parent is `Lean.Lsp.Position` (fields `line`, `character`).
import Lean
namespace Lean
mutual
structure Lsp.R extends Position where
  r : Nat
structure Lsp.T where
  t : Nat
end
end Lean
syntax (name := Lean.Lsp.R.column) "zzP0" : term
#guard_msgs (drop error) in
syntax (name := Lean.Lsp.R.character) "zzP2" : term
example (zzP2 : Nat) : Nat := zzP2
