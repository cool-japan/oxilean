import Lean
namespace zzS
end zzS
namespace zzN
end zzN
namespace zzS.zzN
end zzS.zzN
macro "zzlr " n:ident x:ident y:ident : term =>
  `(let rec $n:ident : Nat := (let rec $x:ident : Lean.Parser.Parser := leading_parser "zzg8"; let rec $y:ident : Nat := 0; 0); 0)
macro "zzexport " n:ident x:ident : command => `(export $n ($x))
macro "zzmk " s:ident n:ident y:ident : command => `(def $s : Nat := zzlr $n zzx $y
  def zzN.zzx : Lean.Parser.Parser := leading_parser "zzh8"
  section
  open $s:ident
  zzexport $n zzx
  end
  syntax "zzt8 " zzx : term)
zzmk zzS zzN zzy
example (zzt8 : Nat) : Nat := zzt8
