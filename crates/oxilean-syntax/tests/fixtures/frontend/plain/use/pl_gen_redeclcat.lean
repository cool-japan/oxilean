-- W11 S4v (sixth run, point 3): `declare_syntax_cat` after a declaration of its quotation
-- parser's name that Lean refused (a field written twice); Lean accepts the definition of
-- `foocat.quot` and reads the quotation by it.
structure foocat.quot where
  x : Nat
  x : Nat
declare_syntax_cat foocat
syntax ident : foocat
#check `(foocat| x)
