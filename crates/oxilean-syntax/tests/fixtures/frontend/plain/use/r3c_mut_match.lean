-- S4w part 3c (checker B's note N1): the elements of a `mutual` block that one elaborator takes share the moment
-- before the first element: the second element's handler does not see the first element's declaration.
import Lean
#guard_msgs (drop error) in
mutual
def zzff (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2)
@[term_parser] def zzff.match_1 : Lean.Parser.Parser := leading_parser "zz1"
end
example (zz1 : Nat) : Nat := zz1
