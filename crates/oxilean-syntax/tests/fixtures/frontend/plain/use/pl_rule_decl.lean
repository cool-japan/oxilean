-- W11 S4n entry 3 (b): a rule on the toolchain command kind `declaration` reaches the definition `syntax` generates (probe Rule3b.lean).
import Lean
open Lean Parser
-- Entry 3 (b): a template rule of the file on the toolchain command kind `declaration`, then
-- `syntax` (which elaborates a generated `def` through elabCommand).
macro_rules | `($_:declaration) => `(syntax "tokDecl" : term)
syntax "fooD" : term
#check tokDecl
#check fooD
