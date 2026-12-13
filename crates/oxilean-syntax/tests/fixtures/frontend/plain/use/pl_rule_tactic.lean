-- W11 S4n entry 3 (c): a rule of the file on a toolchain TACTIC kind does not reach a parser
-- definition or a `syntax` (no tactic block in what they elaborate): Lean registers.
import Lean
open Lean Parser
macro_rules | `(tactic| trivial) => `(tactic| rfl)
def pT : Parser := ident >> ident
syntax "fooT " pT : term
#check fooT abc xyz
