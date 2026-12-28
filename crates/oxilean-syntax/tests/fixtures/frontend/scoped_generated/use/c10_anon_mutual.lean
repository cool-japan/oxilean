import Lean
macro "zzmka" : command => `(def zzf (k : Nat) : Nat := zzgo k
    where zzgo (j : Nat) : Nat := j)
macro "zzmkb" : command => `(mutual
  def zzg (k : Nat) : Nat := zzgo k
    where zzgo (j : Nat) : Nat := j
  @[term_parser] def zzp : Lean.Parser.Parser := leading_parser "zzk7"
  end)
zzmka
zzmkb
example (zzk7 : Nat) : Nat := zzk7
