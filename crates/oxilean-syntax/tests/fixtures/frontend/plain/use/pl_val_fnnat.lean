-- W11 S4r: a string literal at a `Nat` parameter of a USER parser function that passes it on to `checkPrec` (`g "a"`, `g (n : Nat) := checkPrec n >> ident`). Positive control first (`g 5`: known). Lean fails `qs` (a `String` where a `Nat` is expected); the syntax naming it registers nothing; the port: the gap at `def qs`
import Lean
open Lean Parser
def g (n : Nat) : Parser := checkPrec n >> ident
def q5 : Parser := g 5
syntax "zzgn" q5 : term
#check (zzgn foo)
def qs : Parser := g "a"
syntax "zzgs" qs : term
#check (zzgs foo)
#check (zzgs)
