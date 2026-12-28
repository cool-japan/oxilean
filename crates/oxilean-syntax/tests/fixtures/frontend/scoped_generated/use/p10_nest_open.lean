import Lean
namespace zzq
end zzq
macro "zzopen " n:ident x:ident : command => `(open $n ($x))
macro "zzmk " n:ident : command => `(def $n : Nat := 0
    where zzgo : Lean.Parser.Parser := leading_parser "zzg2"
  zzopen $n zzgo
  syntax "zzt2 " zzgo : term)
zzmk zzq
example (zzt2 : Nat) : Nat := zzt2
