-- W11 S4r: a string literal at a `Nat` position of a toolchain combinator, directly (`checkPrec "a"`). Positive control first (`checkPrec 5`: known). Lean fails the definition (a `String` where a `Nat` is expected) and the syntax naming it registers nothing; the port: the gap at `def qs`
import Lean
open Lean Parser
def q5 : Parser := checkPrec 5 >> ident
syntax "zzsn" q5 : term
#check (zzsn foo)
def qs : Parser := checkPrec "a" >> ident
syntax "zzss" qs : term
#check (zzss foo)
#check (zzss)
