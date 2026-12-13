import Mathlib.Util.Superscript
open Lean Parser Mathlib.Tactic
def myMap2 : Superscript.Mapping := Superscript.mkMapping "ᵃᵇ" "ab"
def myScript2 (p : Parser) : Parser :=
  Superscript.scriptParser myMap2 "myScript2" "expected my character" p
@[term_parser]
def myTerm2 := leading_parser (withAnonymousAntiquot := false) myScript2 termParser
#check ᵇ
