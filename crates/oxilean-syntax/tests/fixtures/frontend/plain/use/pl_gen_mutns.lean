-- Eighth run, finding A-H6a: a namespaced structure in a `mutual` block with an atomic sibling.
-- Lean resolves the parent in the block's namespace `Lean` (`expandMutualNamespace` opens the
-- common prefix, here none): `Lean.Position` (fields `line`, `column`), not `Lean.Lsp.Position`.
import Lean
namespace Lean
mutual
structure Lsp.R extends Position where
  r : Nat
structure T where
  t : Nat
end
end Lean
syntax (name := Lean.Lsp.R.Other) "zzP0" : term
#guard_msgs (drop error) in
syntax (name := Lean.Lsp.R.column) "zzP2" : term
example (zzP2 : Nat) : Nat := zzP2
