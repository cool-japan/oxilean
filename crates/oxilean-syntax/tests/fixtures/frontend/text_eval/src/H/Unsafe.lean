import Lean
/-! W11 S4w (part B): a module whose `Parser` constant has `@[implemented_by]` with an `unsafe`
implementation: Lean makes no code for the constant; an importer names it. -/
open Lean Parser

unsafe def huImpl : Parser := symbol "huB"
@[implemented_by huImpl] def huP : Parser := symbol "huA"
