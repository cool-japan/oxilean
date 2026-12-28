import Lean
namespace zzq
end zzq
macro "zzexport " n:ident x:ident : command => `(export $n ($x))
macro "zzmk " n:ident : command => `(def $n : Nat := 0
    where zzgo : Lean.Parser.Parser := leading_parser "zzg3"
  zzexport $n zzgo
  syntax "zzt3 " zzgo : term)
zzmk zzq
example (zzt3 : Nat) : Nat := zzt3
