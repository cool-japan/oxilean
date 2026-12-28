-- fix turn 1, F-2 (c): `local syntax` with a GLOBAL elab_rules on its private kind
import Lean
open Lean Elab Term
local syntax "zzlse" : term
elab_rules : term | `(zzlse) => do return mkNatLit 5
