module
public import Lean
public meta import Lean
import T3I
open Lean
public meta def zzF : Macro := fun s => pure (Syntax.setKind s `zzb1)
