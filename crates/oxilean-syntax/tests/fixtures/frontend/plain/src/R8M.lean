module
public import Lean
public meta section
namespace A
syntax zzp := "zzinp"
macro "zzm1" : command => `(syntax "zzk1 " zzp : term)
private syntax zzpr := "zzinq"
macro "zzm2" : command => `(syntax "zzk2 " zzpr : term)
end A
