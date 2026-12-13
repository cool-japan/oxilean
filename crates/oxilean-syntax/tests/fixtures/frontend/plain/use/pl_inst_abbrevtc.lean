-- W11 S4p entry 1, foreign: `AndThen` is narrowed, but `P` is an `abbrev` of a toolchain type (it unfolds: no user type), so the instance is foreign; real Lean picks it for `>>` in the later definition
import Lean
open Lean Parser
abbrev P := Lean.Parser.Parser
instance myAT : AndThen P := ⟨fun a b => Lean.Parser.andthen a (Lean.Parser.andthen (symbol "zz") (b ()))⟩
def pB : Parser := ident >> ident
syntax "fooAB " pB : term
#check fooAB a zz b
#check fooAB a b
