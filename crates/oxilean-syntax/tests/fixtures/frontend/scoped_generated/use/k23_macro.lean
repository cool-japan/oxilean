import Lean
macro "zzmk" : command => `(mutual
  def zzf (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2)
  @[term_parser] def zzf.match_1 : Lean.Parser.Parser := leading_parser "zz23"
  end)
zzmk
example (zz23 : Nat) : Nat := zz23
