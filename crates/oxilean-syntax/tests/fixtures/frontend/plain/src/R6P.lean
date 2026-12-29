import Lean
namespace A
private syntax zzp := "zzinp"
macro "zzm1" : command => `(syntax "zzk1 " zzp : term)
private def zzq : Lean.Parser.Parser := leading_parser "zzinq"
macro "zzm2" : command => `(syntax "zzk2 " zzq : term)
macro (name := zzown) "zzm3" : command => `(syntax "zzk3 " zzown : term)
end A
