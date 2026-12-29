import Lean
/-! W11 S4w (part B): `@[implemented_by]` on a `Parser` with an `unsafe` implementation: Lean
makes no code for the constant and refuses the `syntax`; the port must not take the text value. -/
open Lean Parser

unsafe def pxImpl : Parser := symbol "unsafeB"
@[implemented_by pxImpl] def pxText : Parser := symbol "unsafeA"
syntax "unsafeuse " pxText : term
#check unsafeuse unsafeA
#check unsafeuse unsafeB
