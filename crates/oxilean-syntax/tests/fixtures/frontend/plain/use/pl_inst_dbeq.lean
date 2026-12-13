-- W11 S4p (the catcher of the `deriving instance C for T` narrowing): `BEq` is not narrowed by the class table (its one position is top-open), so `deriving instance BEq for U` at a user type stays foreign (the wide side); Lean registers the later syntax
import Lean
open Lean Parser
inductive U where
  | a
  | b
deriving instance BEq for U
syntax "fooDB" : term
#check fooDB
