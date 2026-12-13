import Lean
/-! S4h entry 2: `@[implemented_by]` with a safe implementation (no `unsafe` definition before
it): Lean evaluates the implementation, the port must not take the text value. -/
open Lean

def pdSafeImpl : ParserDescr := ParserDescr.symbol "safeB"
@[implemented_by pdSafeImpl] def pdSafe : ParserDescr := ParserDescr.symbol "safeA"
syntax "safeuse " pdSafe : term
#check safeuse safeA
#check safeuse safeB
