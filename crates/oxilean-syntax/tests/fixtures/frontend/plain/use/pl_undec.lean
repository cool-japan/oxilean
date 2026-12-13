-- W11 S4n (the plain elaboration context): the consumer rule: a syntax naming an own undecided constant (finding C3; probe UndecClasses.lean)
import Lean
open Lean Parser

-- Control: a plain parser definition
def pPlainC : Parser := ident
syntax "fooPlainC " pPlainC : term
#check fooPlainC abc

-- S4l undecided classes (the port enters no constant for these)
opaque pOpq : Parser
#check pOpq
syntax "fooOpq " pOpq : term
#check fooOpq abc

def pNoTy := ident
#check pNoTy
syntax "fooNoTy " pNoTy : term
#check fooNoTy abc

def pAsc := (ident : Parser)
#check pAsc
syntax "fooAsc " pAsc : term
#check fooAsc abc

def pAt : @Parser := ident
#check pAt
syntax "fooAt " pAt : term
#check fooAt abc

-- a parser definition whose body does not elaborate (Lean adds it with `sorry`)
def pErr : Parser := notAThingAnywhere
#check pErr
syntax "fooErr " pErr : term
#check fooErr abc

-- a parser definition in a `mutual` block
mutual
def pMut : Parser := ident
end
#check pMut
syntax "fooMut " pMut : term
#check fooMut abc
