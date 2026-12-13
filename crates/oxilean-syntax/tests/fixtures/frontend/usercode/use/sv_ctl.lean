import Lean
open Lean Parser
-- S4m entry 2, control: the same definitions without section variables are parser constants.
def pCtl : Parser := ident
syntax "fooCtl " pCtl : term
#check fooCtl abc
def qc : MetaM Syntax := `(pCtl| abc)
