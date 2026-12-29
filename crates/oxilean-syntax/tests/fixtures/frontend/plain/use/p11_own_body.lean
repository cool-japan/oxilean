import Lean
syntax zzself12 := "zzin12"
namespace T12
macro (name := zzself12) "zzt12" : command => `(@[term_parser] def zzd12 : Lean.ParserDescr := zzself12)
end T12
example (zzin12 : Nat) : Nat := zzin12
zzt12
example (zzin12 : Nat) : Nat := zzin12
example : Nat := zzt12
