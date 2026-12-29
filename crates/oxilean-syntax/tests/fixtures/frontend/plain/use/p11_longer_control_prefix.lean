import Lean
section
open Lean in
@[term_parser] def Parser : Lean.Parser.Parser := leading_parser "zzkdb17 " >> Parser.symbol "zzidb17"
end
example (zzkdb17 : Nat) : Nat := zzkdb17
