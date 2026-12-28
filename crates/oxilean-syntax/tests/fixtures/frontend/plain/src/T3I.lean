module
public import Lean
public meta import Lean
open Lean
public meta instance (priority := high) zzinst : Pure MacroM := ⟨fun _ => Macro.throwUnsupported⟩
