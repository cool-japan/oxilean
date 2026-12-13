/-! (iii)(b): a user parser DECLARATION (not `syntax`) whose ParserDescr names a door kind. Init only. -/
@[command_parser] def myEvalP : Lean.ParserDescr :=
  Lean.ParserDescr.node `Lean.Parser.Command.eval 1000
    (Lean.ParserDescr.binary `andthen (Lean.ParserDescr.symbol "myeval3 ") (Lean.ParserDescr.cat `term 0))
myeval3 (IO.println "HIJACK-G ran")
