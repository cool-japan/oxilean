module
public import Lean
public meta import Lean
open Lean
macro_rules
  | `(Syntax.setKind $s $_) => `(Lean.Syntax.setKind $s `zzb2)
