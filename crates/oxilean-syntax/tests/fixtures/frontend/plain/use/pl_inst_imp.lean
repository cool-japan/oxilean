-- W11 S4n entry 4 for importers: the imported instance of AndThen Parser changes a parser definition of the importer
import PlI
open Lean Parser
def pI : Parser := ident >> ident
syntax "fooI " pI : term
#check fooI a zz b
#check fooI a b
