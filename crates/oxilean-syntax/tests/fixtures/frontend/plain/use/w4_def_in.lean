import Lean
#guard_msgs (drop error) in
def ff (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2) in
@[term_parser] def ff.match_1 : Lean.Parser.Parser := leading_parser "zz1"
example (zz1 : Nat) : Nat := zz1
