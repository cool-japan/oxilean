import Lean
-- check6/probes/ih6.lean case 2: a user inline renderer registered with @[doc_inline_md] (an R row), then inherit_doc
open Lean Doc
structure MyInl where
  n : Nat
deriving TypeName
/-- A plain Markdown docstring. -/
def src := 1
@[doc_inline_md] def rendI : InlineMdRendererOf MyInl := fun _ _ _ => pure #["x"]
def tgt2 := 1
attribute [inherit_doc src] tgt2
#check tgt2
