-- S4w part 3d (case 1, Lean's own words): the block of r3c_mut_match without `#guard_msgs`: the matcher Lean
-- generates below the first element carries the second element's name.
import Lean
mutual
def zzff (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2)
@[term_parser] def zzff.match_1 : Lean.Parser.Parser := leading_parser "zz1"
end
example (zz1 : Nat) : Nat := zz1
