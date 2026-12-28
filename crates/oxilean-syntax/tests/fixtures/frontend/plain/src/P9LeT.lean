-- fix turn 1, F-2: `local elab … : term`: a GLOBAL elab_rules on a kind private to this module
import Lean
open Lean Elab Term
local elab "zzlet" : term => do return mkNatLit 5
