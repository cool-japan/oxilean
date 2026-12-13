import Lean
-- audit-cost/ih.lean case 1 / ih6.lean case 1 without the run_cmd: a right-typed renderer that is NOT registered, then inherit_doc (known)
open Lean Doc
structure MyBlk where
  n : Nat
deriving TypeName
/-- A plain Markdown docstring. -/
def src := 1
def rendPlain : BlockMdRendererOf MyBlk := fun _ _ _ _ => pure #["y"]
def tgt1 := 1
attribute [inherit_doc src] tgt1
#check tgt1
