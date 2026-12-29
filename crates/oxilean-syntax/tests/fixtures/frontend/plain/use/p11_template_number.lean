import Lean
namespace A
def zzn : Nat := 60
macro "zzmf " n:ident : command => `(def $n : Nat := zzn)
end A
def zzn : Nat := 70
zzmf zzv
@[term_parser] def zzp3 : Lean.Parser.Parser := leading_parser:zzv "zzkf"
example : Nat := 1 + zzkf
