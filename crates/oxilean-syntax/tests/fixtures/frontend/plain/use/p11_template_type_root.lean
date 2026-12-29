import Lean
section
macro "zzd75" : command => `(@[term_parser] def zzd : Lean.Parser.Parser := leading_parser "zzk75")
namespace B2
def Lean.Parser.Parser : Nat := 0
zzd75
end B2
example (zzk75 : Nat) : Nat := 0
end
