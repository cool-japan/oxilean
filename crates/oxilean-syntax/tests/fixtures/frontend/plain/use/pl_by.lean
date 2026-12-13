-- W11 S4n (finding C5): a `by` block under section variables whose types are shown not to be
-- classes (a universe and a variable-headed type): the port cannot see what a tactic uses.
import Lean
open Lean Parser
section H
variable (α : Type) (a : α)
def pBy : Parser := ident >> ident
where aux : Nat := by exact 0
end H
#check pBy
syntax "fooBy " pBy : term
#check fooBy abc xyz
