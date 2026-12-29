import Lean
namespace zzN
scoped syntax "zzk30" : term
end zzN
macro "zzopen " n:ident : command => `(open $n:ident)
macro "zzmk" : command => `(zzopen zzN)
zzmk
example (zzk30 : Nat) : Nat := zzk30
