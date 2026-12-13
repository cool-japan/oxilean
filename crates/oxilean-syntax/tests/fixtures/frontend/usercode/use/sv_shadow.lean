import Lean
open Lean Parser
-- S4m entry 2 (finding F2, probe `w11-s4l-final/probes/ParserShadow.lean`): a section
-- variable wins over a global for an identifier; a variable the body uses becomes a binder of
-- the constant (`Lean/Elab/MutualDef.lean:595-611`), whose type is then a function type: no
-- parser (`isParser`, `Lean/Parser/Extension.lean:798-808`).
section S
variable (ident : Parser)
def pShadow : Parser := ident
end S
def pGlobal : Parser := ident
syntax "fooShadow " pShadow : term
syntax "fooGlobal " pGlobal : term
#check fooGlobal abc
#check fooShadow abc
