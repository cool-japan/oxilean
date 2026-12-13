-- W11 S4n entry 4, the wide side: a class whose parent is a toolchain class at a variable makes the instance `toMonad`, which the port cannot show harmless; Lean registers the later syntax
import Lean
open Lean Parser
structure S where
  x : Nat
  deriving BEq, Repr
class MyMonadLike (m : Type → Type) extends Monad m
syntax "fooW" : term
#check fooW
