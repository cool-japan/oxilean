-- Eighth run, finding A-H6a: the names of the block share the prefix `Lean`, which Lean opens;
-- `Position` is `Lean.Position` in both forms of the names. The free name `character` is a field
-- of `Lean.Lsp.Position`, `column` one of `Lean.Position`.
import Lean
mutual
structure Lean.Lsp.R extends Position where
  r : Nat
structure Lean.T where
  t : Nat
end
syntax (name := Lean.Lsp.R.character) "zzP0" : term
#guard_msgs (drop error) in
syntax (name := Lean.Lsp.R.column) "zzP2" : term
example (zzP2 : Nat) : Nat := zzP2
