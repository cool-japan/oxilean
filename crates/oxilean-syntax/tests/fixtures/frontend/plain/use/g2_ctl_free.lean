import Lean
-- control of group 2: the first part NAMES its constant, the second part declares a free name that is NOT
-- below it (a name below it is held in doubt by the rule of generated names)
syntax (name := goo) "goo" : term in
@[term_parser] def gooFree : Lean.Parser.Parser := leading_parser "zzC"
#guard_msgs (drop error) in
example : Nat := zzC
-- last: with the token `zzC` this binder does not parse
example (zzC : Nat) : Nat := zzC
