-- Eighth run: a `mutual` block inside a namespace, with a `private` and a `protected` element and
-- the shared prefix `Lsp`. Lean opens `Lean.Lsp` for the block, so the parent `Position` of
-- `Lean.Lsp.R` is `Lean.Lsp.Position` (fields `line`, `character`).
import Lean
namespace Lean
mutual
structure Lsp.R extends Position where
  r : Nat
protected structure Lsp.Q where
  q : Nat
private structure Lsp.V where
  v : Nat
end
end Lean
syntax (name := Lean.Lsp.R.column) "zzN0" : term
#guard_msgs (drop error) in
syntax (name := Lean.Lsp.R.character) "zzN1" : term
example (zzN1 : Nat) : Nat := zzN1
