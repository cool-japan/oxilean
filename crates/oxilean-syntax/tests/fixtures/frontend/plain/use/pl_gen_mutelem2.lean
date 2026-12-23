-- R1b-F4: an element made by a macro of the file, without a name of the macro's own: Lean
-- expands it first, so the block has no common namespace and `Position` is `Lean.Position`.
import Lean
open Lean
macro "zzelem " d:Lean.Parser.Command.declaration : command => `($d:declaration)
mutual
structure Lean.Lsp.R2 extends Position where
  r : Nat
zzelem structure Q1 where a : Nat
end
syntax (name := Lean.Lsp.R2.character) "zzM1" : term
#guard_msgs (drop error) in
syntax (name := Lean.Lsp.R2.column) "zzM2" : term
example (zzM2 : Nat) : Nat := zzM2
