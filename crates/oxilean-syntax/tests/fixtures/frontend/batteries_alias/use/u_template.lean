import Batteries.Tactic.Alias
namespace N
syntax zzp := "zzinp"
macro "zzma " n:ident " := " t:ident : command => `(alias $n := $t)
macro "zzmo " n:ident : command => `(zzma $n := zzp)
end N
namespace M
zzmo zzal
syntax "zzk " zzal : term
end M
example : Nat := zzk zzinp
example : Nat := zzk 0
namespace K
syntax instReprS := "zzinr"
namespace A
structure S where x : Nat deriving Repr
macro "zzmg " n:ident : command => `(alias $n := instReprS)
end A
end K
zzmg zzag
syntax "zzl " zzag : term
example (zzl : Nat) : Nat := zzl
syntax zzself := "zzino"
namespace L
macro (name := zzself) "zzms " n:ident : command => `(alias $n := zzself)
end L
zzms zzas
syntax "zzj " zzas : term
example : Nat := zzj zzino
example : Nat := zzj zzms a
