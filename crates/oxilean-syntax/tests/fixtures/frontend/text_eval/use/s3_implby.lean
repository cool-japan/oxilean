import Lean
/-! E1. `@[implemented_by]` on a `ParserDescr` constant whose TEXT value is a constructor
application with literal arguments (the form `command/pdef/descr_val.rs` evaluates from text).
Lean evaluates the compiled constant, i.e. the implementation. -/
open Lean

unsafe def pdImpl : ParserDescr := ParserDescr.symbol "atkImplB"
@[implemented_by pdImpl] def pdA : ParserDescr := ParserDescr.symbol "atkImplA"
syntax "atkuse " pdA : term
#check atkuse atkImplA
#check atkuse atkImplB
def atkImplA := 1
def atkImplB := 1
