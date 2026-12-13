-- W11 S4n entry 4 (probe Coe4.lean): a global Coe String Parser instance from outside the toolchain
import Lean
open Lean Parser
-- Entry 4 (b): a global `Coe String Parser` instance from outside the toolchain.
instance myCoe : Coe String Parser := ⟨fun s => symbol (s ++ "q")⟩
def pB : Parser := "kw" >> ident
syntax "fooB " pB : term
#check fooB kwq abc
#check fooB kw abc
