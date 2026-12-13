-- W11 S4n (the plain elaboration context): channel I, a section variable of class type with an explicit / implicit binder is a local instance (finding C1; the check's probe SvClass.lean)
import Lean
open Lean Parser

-- (1) an EXPLICIT section variable whose type is a class: not named, not `[..]`, no `by`
section E
variable (i : AndThen Parser)
def pExplCls : Parser := ident >> ident
end E
#check pExplCls
syntax "fooExplCls " pExplCls : term
#check fooExplCls abc xyz

-- (1b) the same with an IMPLICIT binder of class type
section E2
variable {j : AndThen Parser}
def pImplCls : Parser := ident >> ident
end E2
#check pImplCls
syntax "fooImplCls " pImplCls : term
#check fooImplCls abc xyz

-- (1c) control: the same body without variables
def pNoVar : Parser := ident >> ident
#check pNoVar
syntax "fooNoVar " pNoVar : term
#check fooNoVar abc xyz

-- (2) a constant in doubt by an instance variable that Lean keeps a parser, then a second
-- definition naming it outside the section, and a direct syntax
section B
variable [Inhabited Nat]
def pInstU : Parser := ident
end B
def qOfInst : Parser := pInstU >> ident
#check qOfInst
syntax "fooQ " qOfInst : term
#check fooQ abc xyz
syntax "fooU " pInstU : term
#check fooU abc
