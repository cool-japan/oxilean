-- S4w part 3d (case 2): the elements of r3d_mut_msg in the other order: the declaration named `zzff.match_1`
-- first, `zzff` with its `match` second.
import Lean
mutual
@[term_parser] def zzff.match_1 : Lean.Parser.Parser := leading_parser "zz1"
def zzff (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2)
end
example (zz1 : Nat) : Nat := zz1
