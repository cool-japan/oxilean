import Lean
open Lean Parser
-- S4l entry 2: `isParser` (`Lean/Parser/Extension.lean:798-803`) matches the elaborated type
-- syntactically: a type written as an abbreviation or a definition equal to `Parser` is not a
-- parser type, and Lean says "unknown parser" without evaluating anything.
abbrev MyAbbrev := Parser
def pAb : MyAbbrev := ident
def c6 : MetaM Syntax := `(pAb| foo)
def MyDef := Parser
def pDf : MyDef := ident
def c7 : MetaM Syntax := `(pDf| foo)
#check 1
