import Lean
-- audit-cost/ih.lean case 3: a user block renderer registered with @[doc_block_md] (an R row: the registration is the door), then inherit_doc
open Lean Doc
structure MyBlk where
  n : Nat
deriving TypeName
/-- A plain Markdown docstring. -/
def src := 1
@[doc_block_md] def rendReg : BlockMdRendererOf MyBlk := fun _ _ _ _ => pure #["x"]
def tgt3 := 1
attribute [inherit_doc src] tgt3
#check tgt3
