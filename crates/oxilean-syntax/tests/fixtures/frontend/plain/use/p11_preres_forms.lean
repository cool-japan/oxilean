import Lean
namespace zzN
scoped syntax "zzk32" : term
scoped syntax "zzk33" : term
def zzp : Lean.ParserDescr := .node `zzp 1022 (.symbol "zzk34")
end zzN
macro "zzopen " n:ident : command => `(open $n:ident)
macro "zzopenb " n:ident : command => `(zzopen $n)
macro "zzmk" : command => `(zzopenb zzN)
section
zzmk
example (zzk32 : Nat) : Nat := zzk32
end
macro "zzmkb" : command => `(zzopen zzM)
namespace zzM
scoped syntax "zzk35" : term
end zzM
zzmkb
example (zzk35 : Nat) : Nat := zzk35
