-- Eighth run: an element of a `mutual` block made by a macro of the file, which Lean expands
-- before it looks for a common namespace: none (`Q1` is atomic), so the parent `Position` is
-- `Lean.Position`.
import Lean
open Lean
macro "zzelem " i:ident : command => `(structure $i:ident where a : Nat)
mutual
structure Lean.Lsp.R2 extends Position where
  r : Nat
zzelem Q1
end
syntax (name := Lean.Lsp.R2.character) "zzM1" : term
#guard_msgs (drop error) in
syntax (name := Lean.Lsp.R2.column) "zzM2" : term
example (zzM2 : Nat) : Nat := zzM2
