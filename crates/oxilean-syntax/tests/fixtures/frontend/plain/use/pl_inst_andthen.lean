-- W11 S4n entry 4 (probe Inst4.lean): a global instance of AndThen Parser from outside the toolchain changes a later parser definition
import Lean
open Lean Parser

-- Entry 4 (a): a global instance of `AndThen Parser` from outside the toolchain, declared
-- before a parser definition that uses `>>`.
instance myAndThen : AndThen Parser := ⟨fun p q => Lean.Parser.andthen p (Lean.Parser.andthen (symbol "zz") (q ()))⟩
def pA : Parser := ident >> ident
syntax "fooA " pA : term
#check fooA abc zz xyz
#check fooA abc xyz
