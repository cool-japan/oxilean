-- Eighth run: a `mutual` block made by a macro of the file. No namespace is common (`Q0` is
-- atomic), so the parent `Position` of `Lean.Lsp.R` is `Lean.Position`.
import Lean
open Lean
macro "zzblock " i:ident c:command : command =>
  `(mutual $c:command structure $i:ident where a : Nat end)
zzblock Q0 structure Lean.Lsp.R extends Position where
  r : Nat
syntax (name := Lean.Lsp.R.character) "zzM0" : term
#guard_msgs (drop error) in
syntax (name := Lean.Lsp.R.column) "zzM3" : term
example (zzM3 : Nat) : Nat := zzM3
