import Lean
namespace zzN
scoped syntax "zzk31" : term
end zzN
macro "zzopen " n:ident : command => `(open $n:ident)
macro "zzmk " n:ident : command => `(zzopen $n)
zzmk zzN
example (zzk31 : Nat) : Nat := zzk31
