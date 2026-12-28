module
public import Lean
public meta import Lean
public meta import T2F
open Lean
attribute [macro zzq] zzF
zzcmdq
example (zzold : Nat) : Nat := zzold
run_cmd logInfo m!"{Lean.isMarkedMeta (← getEnv) `zzF} {((← getEnv).getModuleIdxFor? `zzF).isSome} {(← getEnv).header.isModule}"
