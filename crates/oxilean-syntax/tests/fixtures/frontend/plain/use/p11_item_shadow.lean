import Lean
namespace A
syntax zzitem := "zzin"
macro "zzdef8" : command => `(syntax "zzk61" zzitem : command)
end A
declare_syntax_cat zzitem
syntax "zzjn" : zzitem
zzdef8
zzk61 zzin
zzk61 zzjn
