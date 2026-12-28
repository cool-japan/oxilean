import Lean
syntax (name := zzK) "zzk" : command
syntax (name := zzD) "zzd " command : doElem
syntax (name := zzW) "zzw " command : term
def zzdo (_h : Nat := by exact (Option.getD (do { zzd zzk; return 1 }) 1)) : Nat := 1
def zzte (_h : Nat := by exact zzw zzk) : Nat := 1
