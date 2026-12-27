-- S4w part 3d (case 6): a preamble (`set_option` before the elements) and a common namespace of the elements'
-- names (`expandMutualNamespace` rewrites the block to `namespace ZzM mutual … end end ZzM`).
import Lean
mutual
set_option pp.all true
def ZzM.zzff (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2)
@[term_parser] def ZzM.zzff.match_1 : Lean.Parser.Parser := leading_parser "zz1"
end
example (zz1 : Nat) : Nat := zz1
