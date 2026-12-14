import Lean
-- S4s entry 0: deriving clauses and a `deriving instance` command whose toolchain handlers add instances a later plain decision can see. `Repr` (narrowed by the class table) on a structure and through the command: harmless, the first syntax registers in a known state; `BEq` (not narrowed) on a structure: a foreign instance, the later syntax is the gap ContextNotPlain/ForeignInstance (the wide side: Lean registers it)
open Lean Parser
structure S where
  x : Nat
  deriving Repr
inductive U where
  | a
  | b
deriving instance Repr for U
syntax "fooDC1" : term
#check fooDC1
structure T where
  x : Nat
  deriving BEq
syntax "fooDC2" : term
#check fooDC2
