-- W11 S4r: a numeral at a `String` parameter of a USER parser function that passes it on to `symbol` (`g 5`, `g (s : String) := symbol s >> ident`). Positive control first (`g "zzfa"`: known). Lean fails `q5` (no `OfNat String 5`); `g` uses its parameter, so the `sorry` stays in the compiled code and the syntax naming `q5` registers nothing; the port: the gap at `def q5`
import Lean
open Lean Parser
def g (s : String) : Parser := symbol s >> ident
def qa : Parser := g "zzfa"
syntax "zzfb" qa : term
#check (zzfb zzfa foo)
def q5 : Parser := g 5
syntax "zzfc" q5 : term
#check (zzfc 5 foo)
#check (zzfc foo)
