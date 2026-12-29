import Batteries.Tactic.Alias
namespace N
syntax zzp := "zzinp"
macro "zzmb " n:ident : command => `(alias $n := zzp)
end N
namespace M
syntax zzp := "zzinm"
zzmb zzal
syntax "zzk " zzal : term
end M
example : Nat := zzk zzinp
example : Nat := zzk zzinm
syntax zzq := "zzinq"
macro "zzmc " n:ident : command => `(alias $n := zzq)
namespace M
syntax zzq := "zzinr"
zzmc zzam
syntax "zzl " zzam : term
end M
example : Nat := zzl zzinq
example : Nat := zzl zzinr
