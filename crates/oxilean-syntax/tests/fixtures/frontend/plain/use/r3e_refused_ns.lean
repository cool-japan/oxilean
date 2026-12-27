-- S4w part 3e (rule R-3e-1): the refused element's name is declared in the namespace of the block; the name that
-- stands is the toolchain's `Nat.add_comm`.
import Lean
namespace Nat
mutual
theorem add_comm : True := trivial
@[term_parser] def zzk : Lean.Parser.Parser := leading_parser "zz5"
end
end Nat
example (zz5 : Nat) : Nat := zz5
