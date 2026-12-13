import Mathlib.Util.Superscript
open Lean Parser Mathlib.Tactic
def myMap := Superscript.mkMapping "ᵃᵇᶜ" "abc"
def myScript (p : Parser) : Parser :=
  Superscript.scriptParser myMap "myScript" "expected my character" p
@[term_parser]
def myTerm := leading_parser (withAnonymousAntiquot := false) myScript termParser
#check ᵃᵇ
