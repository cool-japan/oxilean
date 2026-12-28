import T7Rt
open Lean
macro_rules (kind := X.simp) | `(attr| zzat $k) => `(attr| macro $k)
