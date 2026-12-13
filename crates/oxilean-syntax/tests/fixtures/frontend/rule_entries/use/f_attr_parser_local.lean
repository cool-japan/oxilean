import Lean
open Lean

def zzzAttrP : ParserDescr := ParserDescr.node `zzzAttrK 1024 (ParserDescr.symbol "zzz_attr")

section
attribute [local term_parser] zzzAttrP
#check_failure zzz_attr
end
#check_failure zzz_attr
