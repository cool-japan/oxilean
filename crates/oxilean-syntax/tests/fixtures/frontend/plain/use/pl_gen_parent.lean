-- W11 S4t (group R3, the narrowing of rule (a)): a parent projection named in the text
-- (`extends Hp : P`, `Lean/Parser/Command.lean:306-307`) is a constant `S.Hp` of Lean's
-- environment; `syntax (name := S.Hp)` is refused ('has already been declared').
structure P where
  p : Nat
structure S extends Hp : P where
  x : Nat
syntax (name := S.Hp) "zzhp" : term
#check zzhp
