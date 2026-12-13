-- W11 S4o entry 1: `class abbrev` expands to `class C extends D` and `attribute [instance] C.mk`; the parent `toInhabited` is an instance of a toolchain class (foreign; the wide side)
import Lean
open Lean Parser
class abbrev MyAb (α : Type) := Inhabited α, BEq α
syntax "fooA" : term
#check fooA
