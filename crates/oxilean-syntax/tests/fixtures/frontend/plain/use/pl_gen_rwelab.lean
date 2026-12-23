-- The elaborator of a term macro of the file adds a constant of any name to the environment.
import Lean
open Lean Elab Term Meta
elab "mkd! " : term => do
  addDecl (.defnDecl { name := `freeName, levelParams := [], type := mkConst ``Nat, value := mkNatLit 1, hints := .opaque, safety := .safe })
  return mkNatLit 1
syntax (name := otherName) "zzO" : term
def f : Nat := mkd!
#guard_msgs (drop error) in
syntax (name := freeName) "zzE" : term
example (zzE : Nat) : Nat := zzE
