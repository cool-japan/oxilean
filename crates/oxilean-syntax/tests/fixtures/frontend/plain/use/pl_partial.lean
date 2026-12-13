-- W11 S4n entry 5 (a): partial on a parser definition (off the allow-list: the wide side)
import Lean
open Lean Parser

partial def pP : Parser := ident >> ident
syntax "fooPa " pP : term
#check fooPa a b
