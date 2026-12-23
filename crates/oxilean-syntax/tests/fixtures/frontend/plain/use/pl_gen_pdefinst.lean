-- W11 S4v (finding B-F3): `instReprU` is the instance the `deriving Repr` clause declared;
-- the parser definition of that name is refused, `baz` fails with `unknown parser`.
structure U where
  x : Nat
deriving Repr
def instReprU : Lean.ParserDescr := Lean.ParserDescr.symbol "qq"
syntax "baz" instReprU : term
#check baz qq
