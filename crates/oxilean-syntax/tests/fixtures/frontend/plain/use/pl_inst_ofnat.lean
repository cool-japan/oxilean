-- W11 S4n entry 4 (probe OfNat4.lean): a global OfNat Nat 1024 instance changes the description a later syntax generates
import Lean
open Lean Parser
-- Entry 4 (c): a global `OfNat Nat 1024` instance from outside the toolchain, then `syntax`
-- (its generated description carries the precedence maxPrec = 1024).
instance myOfNat : OfNat Nat 1024 := ⟨5⟩
syntax "fooC" : term
def f (x : Nat) : Nat := x
#check f fooC
#check fooC
