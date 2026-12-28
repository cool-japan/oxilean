import Lean
namespace zzN
end zzN
macro "zzopen " n:ident x:ident : command => `(open $n:ident ($x))
macro "zzmk " n:ident : command => `(inductive zzN.zzI where
    | zzc (a : Nat)
  zzopen $n zzI)
zzmk zzN
zzmk zzN
example : Nat := 0
