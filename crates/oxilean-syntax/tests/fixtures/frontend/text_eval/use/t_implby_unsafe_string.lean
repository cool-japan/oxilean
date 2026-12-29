import Lean
/-! W11 S4w (part B): `@[implemented_by]` on a `String` a description reads, with an `unsafe`
implementation: the description's code reads the implementation. -/
open Lean

unsafe def strImpl : String := "unsafeStrB"
@[implemented_by strImpl] def strText : String := "unsafeStrA"
def pdStr : ParserDescr := ParserDescr.symbol strText
syntax "strunsafe " pdStr : term
#check strunsafe unsafeStrA
#check strunsafe unsafeStrB
