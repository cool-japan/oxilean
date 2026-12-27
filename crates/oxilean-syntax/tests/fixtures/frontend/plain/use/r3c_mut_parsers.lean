-- S4w part 3c (checker B's note N1): two parser definitions in one `mutual` block, the second right below the first.
import Lean
#guard_msgs (drop error) in
mutual
@[term_parser] def zzpA : Lean.Parser.Parser := leading_parser "zzA"
@[term_parser] def zzpA.eq_1 : Lean.Parser.Parser := leading_parser "zz3"
end
example (zz3 : Nat) : Nat := zz3
