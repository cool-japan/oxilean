module
public import Batteries.Tactic.Alias
public import Lean.Parser.Term
open Lean Parser
public def runD : ParserDescr := ParserDescr.symbol "runtok"
public meta alias metaR := runD
syntax "x3" metaR : term
#check x3 runtok
