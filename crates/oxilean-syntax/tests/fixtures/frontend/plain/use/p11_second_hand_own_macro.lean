import Lean
syntax zzs10 := "zzina10"
namespace N10
macro (name := zzs10) "zzma10 " zzs10 : command => `(syntax "zzka10 " zzs10 : term)
end N10
zzma10 zzina10
example : Nat := zzka10 zzina10
example : Nat := zzka10 zzma10 zzina10
