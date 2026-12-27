-- S4w part 3e (rule R-3e-1, the other way): the element is not private, the name that stands is a `private`
-- declaration of an earlier command of the file.
import Lean
private def zzq : Nat := 1
mutual
theorem zzq : True := trivial
@[term_parser] def zzk : Lean.Parser.Parser := leading_parser "zz5"
end
example (zz5 : Nat) : Nat := zz5
