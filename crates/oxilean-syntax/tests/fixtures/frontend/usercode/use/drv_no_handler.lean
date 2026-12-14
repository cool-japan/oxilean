import Lean
-- S4k entry 4a: a structure deriving classes with no deriving handler (toolchain only): Lean reports "No deriving handlers" and runs nothing
class MyC (α : Type) where
  f : α → Nat
structure S where
  x : Nat
  deriving ToString
structure T where
  x : Nat
  deriving MyC
#check 1
