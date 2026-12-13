-- W11 S4p entry 1: an instance of a toolchain class the class table narrows (`Repr`: one parameter, rigid at its top priority) at a user type: harmless; Lean registers the later definition and syntax as without it
import Lean
open Lean Parser
structure S where
  x : Nat
instance : Repr S := ⟨fun _ _ => "S"⟩
def pR : Parser := ident >> ident
syntax "fooR " pR : term
#check fooR a b
