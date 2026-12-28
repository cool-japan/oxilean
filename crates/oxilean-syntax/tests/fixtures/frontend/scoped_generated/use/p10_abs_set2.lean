import Lean
namespace zzS
end zzS
namespace zzN
end zzN
namespace zzS.zzN
end zzS.zzN
macro "zzlr " n:ident x:ident y:ident : term =>
  `(let rec $n:ident : Nat := (let rec $x:ident : Lean.Parser.Parser := leading_parser "zzg6"; let rec $y:ident : Nat := 0; 0); 0)
macro "zzopen " n:ident x:ident : command => `(open $n ($x))
macro "zzmk " s:ident n:ident y:ident : command => `(def $s : Nat := zzlr $n zzx $y
  def zzN.zzx : Lean.Parser.Parser := leading_parser "zzh6"
  open $s:ident
  zzopen $n zzx
  syntax "zzt6 " zzx : term)
zzmk zzS zzN zzy
example (zzt6 : Nat) : Nat := zzt6
