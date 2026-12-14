import Lean
-- S4k entry 4a: `deriving ToString` on a definition (Cli/Basic.lean:229): delta deriving (`elabDefDeriving`, `processDefDeriving`), no handler runs
def ModuleName := Lean.Name
  deriving Inhabited, BEq, Repr, ToString
#check (inferInstance : ToString ModuleName)
