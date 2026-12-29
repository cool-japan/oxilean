import Lean
macro "zzc " p:ident : command => `(mutual
  @[term_parser] def $p : Lean.Parser.Parser := leading_parser "zzk75"
  def _root_.zzM.zzf : Nat := 0
  end)
zzc zzi
example (zzk75 : Nat) : Nat := 0
macro "zzb " p:ident : command => `(mutual
  def _root_.zzM.zzf : Nat := 0
  @[term_parser] def $p : Lean.Parser.Parser := leading_parser "zzk71"
  end)
section
zzb zzg
example (zzk71 : Nat) : Nat := zzk71
@[term_parser] def zzg : Lean.Parser.Parser := leading_parser "zzk72"
example (zzk72 : Nat) : Nat := 0
end
