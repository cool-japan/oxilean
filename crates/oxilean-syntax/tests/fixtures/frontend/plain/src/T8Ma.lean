import Lean
open Lean Elab
@[term_parser] def zzP : Parser.Parser := Parser.leadingNode `X.simp Parser.maxPrec (Parser.symbol "zzt " >> Parser.termParser)
macro_rules (kind := X.simp) | `(zzt $x) => `($x)
