-- W11 S4n entry 5 (b) (probe probes5/Hyg.lean): set_option hygiene false before a template whose expansion declares a syntax
import Lean
open Lean Parser
-- Entry 5 (b): `set_option hygiene false` before a macro whose expansion declares a syntax
set_option hygiene false in
macro "mkS" : command => `(syntax "fooH" : term)
mkS
#check fooH
