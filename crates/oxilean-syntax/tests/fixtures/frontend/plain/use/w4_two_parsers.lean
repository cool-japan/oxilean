import Lean
#guard_msgs (drop error) in
@[term_parser] def pA : Lean.Parser.Parser := leading_parser "zzA" in
@[term_parser] def pA.eq_1 : Lean.Parser.Parser := leading_parser "zz3"
example (zz3 : Nat) : Nat := zz3
