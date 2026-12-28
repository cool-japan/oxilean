import Lean
macro "zzmk" n:ident m:ident : command => `(mutual
  def $n (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2)
  @[term_parser] def $m : Lean.Parser.Parser := leading_parser "zz23"
  end)
zzmk zzf zzf.match_1
example (zz23 : Nat) : Nat := zz23
