-- fix turn 1, F-2 (c): `local syntax` with a GLOBAL macro_rules on its private kind
import Lean
local syntax "zzlsm" : term
macro_rules | `(zzlsm) => `(5)
