import Lean
syntax zzself5 := "zzin5"
namespace T5
local macro (name := zzself5) "zzt5" : command => `(syntax "zzu5 " zzself5 : term)
zzt5
example : Nat := zzu5 zzt5
example : Nat := zzu5 zzin5
end T5
