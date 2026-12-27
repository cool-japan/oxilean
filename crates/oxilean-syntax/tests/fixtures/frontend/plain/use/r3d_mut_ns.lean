-- S4w part 3d (case 5): the block of r3d_mut_msg inside a namespace: the names compared are the full declared
-- names (`ZzN.zzff`, `ZzN.zzff.match_1`), not the texts.
import Lean
namespace ZzN
mutual
def zzff (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2)
@[term_parser] def zzff.match_1 : Lean.Parser.Parser := leading_parser "zz1"
end
end ZzN
example (zz1 : Nat) : Nat := zz1
