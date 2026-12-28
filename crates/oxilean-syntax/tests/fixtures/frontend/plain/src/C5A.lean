import Lean
syntax (name := zzK) "zzk" : command
syntax (name := zzW) "zzw " command : term
def zzd (_h : True := by exact zzw zzk) : Nat := 1
