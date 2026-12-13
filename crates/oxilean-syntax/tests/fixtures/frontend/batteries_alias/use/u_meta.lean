module
public import Batteries.Tactic.Alias
public import Lean.Parser.Term
open Lean Parser
public def runD : ParserDescr := ParserDescr.symbol "runtok"
public alias runQ := runD
syntax "x1" runQ : term
public meta def metaD : ParserDescr := ParserDescr.symbol "metatok"
public alias metaQ := metaD
syntax "x2" metaQ : term
public meta section
public alias secQ := runD
syntax "x4" secQ : term
end
#check x2 metatok
#check x1 runtok
#check x4 runtok
