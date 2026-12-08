-- The defaults of Lean v4.37.0-rc1's options `autoImplicit` and `relaxedAutoImplicit` (the rule
-- by which an unknown identifier of a declaration's header is bound as an implicit argument,
-- `Lean/Elab/AutoBound.lean`). Run through ~/work/oxilean-corpus/bin/lean-guarded.sh (toolchain
-- only); its output, below the two comment lines, is data/lean_auto_implicit.txt (checked by
-- tests/lean_aliases.rs against src/frontend/recover.rs).
import Lean
open Lean Elab

#eval show CoreM Unit from do
  IO.println s!"autoImplicit\t{autoImplicit.defValue}"
  IO.println s!"relaxedAutoImplicit\t{relaxedAutoImplicit.defValue}"
