-- S4w part 3d (case 5): the block of r3d_mut_msg with both elements `private`.
import Lean
mutual
private def zzff (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2)
@[term_parser] private def zzff.match_1 : Lean.Parser.Parser := leading_parser "zz1"
end
example (zz1 : Nat) : Nat := zz1
