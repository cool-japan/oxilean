import Lean
namespace zzS
end zzS
macro "zzlr " x:ident : term => `(let rec $x:ident : Lean.Parser.Parser := leading_parser "zzg4"; 0)
macro "zzopen " n:ident x:ident : command => `(open $n ($x))
macro "zzmk " n:ident : command => `(def $n : Nat := zzlr zzx
  zzopen $n zzx
  syntax "zzt4 " zzx : term)
zzmk zzS
example (zzt4 : Nat) : Nat := zzt4
