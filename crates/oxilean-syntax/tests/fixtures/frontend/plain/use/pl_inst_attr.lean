-- W11 S4n entry 4: an instance made by `attribute [instance]` on a definition counts like an `instance`
import Lean
open Lean Parser
def myCoe2 : Coe String Parser := ⟨fun s => symbol (s ++ "q")⟩
attribute [instance] myCoe2
def pB2 : Parser := "kw" >> ident
syntax "fooB2 " pB2 : term
#check fooB2 kwq abc
#check fooB2 kw abc
