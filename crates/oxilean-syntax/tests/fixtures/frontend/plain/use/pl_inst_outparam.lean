-- W11 S4o entry 1 (finding N1 of the S4n check): a user type only in the OUT-PARAMETER of HAndThen; Lean picks the instance for `>>` (control first)
import Lean
open Lean Parser
-- control (before any instance)
def pC : Parser := ident >> ident
syntax "fooC " pC : term
#check fooC abc xyz
structure T where
  p : Parser
-- user type T in the output position of HAndThen (an outParam)
instance myH : HAndThen Parser Parser T := ⟨fun a b => ⟨Lean.Parser.andthen a (Lean.Parser.andthen (symbol "zz") (b ()))⟩⟩
def pB1 : Parser := ident >> ident
syntax "fooB1 " pB1 : term
#check fooB1 abc xyz
-- and a coercion from the user type
instance myCoe : Coe T Parser := ⟨fun t => t.p⟩
def pB2 : Parser := ident >> ident
syntax "fooB2 " pB2 : term
#check fooB2 abc zz xyz
#check fooB2 abc xyz
