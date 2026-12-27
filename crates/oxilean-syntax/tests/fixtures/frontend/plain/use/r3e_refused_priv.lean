-- S4w part 3e (rule R-3e-1): the refused element is `private`, the name that stands (the toolchain's) is not.
import Lean
mutual
private theorem Nat.add_comm : True := trivial
@[term_parser] def zzk : Lean.Parser.Parser := leading_parser "zz5"
end
example (zz5 : Nat) : Nat := zz5
