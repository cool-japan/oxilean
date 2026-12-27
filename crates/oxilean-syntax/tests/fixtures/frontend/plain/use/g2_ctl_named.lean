import Lean
-- control of group 2 (replaces the control half of w4_in): the first part NAMES its constant, the
-- second part declares a free name below it
syntax (name := goo) "goo" : term in
@[term_parser] def goo.free : Lean.Parser.Parser := leading_parser "zzC"
#guard_msgs (drop error) in
example : Nat := zzC
-- last: with the token `zzC` this binder does not parse
example (zzC : Nat) : Nat := zzC
