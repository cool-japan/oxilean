import Lean
#guard_msgs (drop error) in
syntax "foo" : term in
@[term_parser] def termFoo.eq_1 : Lean.Parser.Parser := leading_parser "zz2"
example (zz2 : Nat) : Nat := zz2
