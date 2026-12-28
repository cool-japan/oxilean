-- fix turn 1, F-2: `local elab … : tactic`: a GLOBAL elab_rules on a kind private to this module
import Lean
open Lean Elab Tactic
local elab "zzletac" : tactic => pure ()
