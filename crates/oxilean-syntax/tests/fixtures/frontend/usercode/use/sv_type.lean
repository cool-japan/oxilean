import Lean
open Lean Parser
-- S4m entry 2: the section variable in the written TYPE (`variable (Parser : Type)`): the
-- constant takes the variables as binders (a function type), not a parser.
section T
variable (Parser : Type) (x : Parser)
def pTy : Parser := x
end T
syntax "fooTy " pTy : term
#check fooTy abc
