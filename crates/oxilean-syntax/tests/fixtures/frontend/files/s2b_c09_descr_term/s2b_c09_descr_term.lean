import Lean
open Lean
def dq1 : ParserDescr := ParserDescr.node `dq.k1 1024 (ParserDescr.symbol "dq1!")
syntax "use1 " dq1 : term
def e1 := use1 dq1!
open Parser in
def dq2 : Lean.ParserDescr := .node `dq.k2 maxPrec (.binary `andthen (.symbol "dq2!") (.const `num))
syntax "use2 " dq2 : term
def e2 := use2 dq2! 7
def dq3 := ParserDescr.node `dq.k3 (prec := 1024) <| ParserDescr.binary `andthen (ParserDescr.nonReservedSymbol "dq3" false) (ParserDescr.cat `term 0)
syntax "use3 " dq3 : term
def e3 := use3 dq3 5
def dq4 : ParserDescr := .node `dq.k4 1024 (.binary `andthen (.symbol "dq4!") (.sepBy (.const `num) "," (.symbol ", ") (allowTrailingSep := true)))
syntax "use4 " dq4 : term
def e4 := use4 dq4! 1, 2,
def dq5 : ParserDescr := .node `dq.k5 1024 (.binary `andthen (.symbol "dq5!") (.sepBy1 (.const `ident) ";" (.symbol "; ")))
syntax "use5 " dq5 : term
def e5 := use5 dq5! a; b
def dq6 : ParserDescr := .node `dq.k6 1024 (.binary `andthen (.unicodeSymbol "⟪⟪" "<<<" false) (.unary `optional (.const `num)))
syntax "use6 " dq6 : term
def e6 := use6 <<< 3
def e6b := use6 ⟪⟪
def dq7 : ParserDescr := .nodeWithAntiquot "dq7" `dq.k7 (.binary `andthen (.symbol "dq7!") (.parser ``Lean.Parser.Term.binderIdent))
syntax "use7 " dq7 : term
def e7 := use7 dq7! _
def dq8 : TrailingParserDescr := .trailingNode `dq.k8 65 0 (.binary `andthen (.symbol " dq8! ") (.cat `term 66))
def dq9 : ParserDescr := ParserDescr.node `dq.k9 1024 (ParserDescr.symbol (toString "dq9!"))
syntax "use9 " dq9 : term
def e9 := use9 dq9!
def dqx : ParserDescr := .node `dq.kx 1024 (.binary `andthen dq1 (.symbol "x!"))
syntax "usex " dqx : term
def ex := usex dq1! x!
