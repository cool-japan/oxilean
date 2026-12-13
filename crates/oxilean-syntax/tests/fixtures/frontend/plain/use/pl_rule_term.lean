-- W11 S4n entry 3 (a): a template rule of the file on the toolchain term kind of `>>` (probe Rule3a.lean).
import Lean
open Lean Parser
-- Entry 3 (a): a template rule of the file on the toolchain term kind of `>>`, then a parser
-- definition whose body uses `>>`.
macro_rules | `($a >> $b) => `(Lean.Parser.andthen $a (Lean.Parser.andthen (symbol "zz") $b))
def pR : Parser := ident >> ident
syntax "fooR " pR : term
#check fooR abc zz xyz
#check fooR abc xyz
