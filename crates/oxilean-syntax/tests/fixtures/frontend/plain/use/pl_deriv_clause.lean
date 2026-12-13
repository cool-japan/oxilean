-- W11 S4n entry 3: the same rule on `mutual` and a `deriving` CLAUSE of `inductive`.
import Lean
macro_rules | `(mutual $_ds* end) => `(syntax "tokDerivC" : term)
inductive Foo where | a | b
  deriving Repr
#check tokDerivC
#check 1
