-- W11 S4n entry 5 (b): options in the scope of a syntax-defining command: an allow-listed one (known) and one off the list (the wide side)
import Lean
open Lean Parser

set_option linter.unusedVariables false
set_option maxRecDepth 1000
syntax "fooL" : term
#check fooL
set_option backward.synthInstance.canonInstances false
syntax "fooOpt" : term
#check fooOpt
