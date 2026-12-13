-- W11 S4n entry 4 (probe probes6/Erase.lean, control EraseCtl.lean): erasing the toolchain's AndThen Parser instance changes a later parser definition
import Lean
open Lean Parser
-- Hypothesis: erasing the toolchain's `AndThen Parser` instance changes a later parser definition.
attribute [-instance] Lean.Parser.instAndThenParser
def pE : Parser := ident >> ident
syntax "fooE " pE : term
#check fooE a b
