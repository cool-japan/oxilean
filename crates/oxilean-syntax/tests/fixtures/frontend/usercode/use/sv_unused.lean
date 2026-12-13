import Lean
open Lean Parser
-- S4m entry 2, control: an explicit section variable the definition does not use is not a
-- binder of the constant (probe `ParserVars.lean`, `pPlain : Parser`): a parser constant.
section D
variable (k : Nat)
def pUnused : Parser := ident
end D
syntax "fooUnused " pUnused : term
#check fooUnused abc
