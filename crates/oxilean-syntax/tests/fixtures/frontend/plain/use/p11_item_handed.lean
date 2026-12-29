import Lean
namespace A
syntax zzitem := "zzin"
macro "zzs2 " p:ident : command => `(syntax "zzk02" $p:ident : term)
macro "zzdef2" : command => `(zzs2 zzitem)
end A
zzdef2
example (zzk02 : Nat) : Nat := 0
