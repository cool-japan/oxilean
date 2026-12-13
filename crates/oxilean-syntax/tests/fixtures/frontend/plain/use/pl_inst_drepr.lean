-- W11 S4p entry 1: a `deriving Repr` clause and `deriving instance Repr for` a user type (and the `SizeOf` instances Lean makes for both types): harmless by the class table; Lean registers the later definition and syntax
import Lean
open Lean Parser
structure S where
  x : Nat
  deriving Repr
inductive U where
  | a
  | b
deriving instance Repr for U
def pD : Parser := ident >> ident
syntax "fooDR " pD : term
#check fooDR a b
