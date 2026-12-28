import Lean
namespace zzN
end zzN
macro "zzopen " n:ident x:ident : command => `(open $n ($x))
macro "zzmk " n:ident : command => `(inductive zzN.zzI where
    | zza
    | zzb
  zzopen $n zzI)
zzmk zzN
example : Nat := 0
