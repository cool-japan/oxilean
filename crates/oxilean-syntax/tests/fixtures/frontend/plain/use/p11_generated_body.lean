import Lean
namespace N7
def instReprS : Lean.Parser.Parser := leading_parser "zzin7"
namespace A
structure S where
  x : Nat
  deriving Repr
macro "zzm71" : command => `(@[term_parser] def zzd : Lean.Parser.Parser := leading_parser "zzk71 " >> instReprS)
end A
zzm71
end N7
example (zzk71 : Nat) : Nat := zzk71
