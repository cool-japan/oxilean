-- S4w part 3d (case 7): the two declarations of r3d_mut_msg as two parts of ONE command that is no block.
import Lean
macro "both! " a:command b:command : command => `($a:command $b:command)
both! def zzff (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2)
@[term_parser] def zzff.match_1 : Lean.Parser.Parser := leading_parser "zz1"
example (zz1 : Nat) : Nat := zz1
