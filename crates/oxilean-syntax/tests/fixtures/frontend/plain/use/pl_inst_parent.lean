-- W11 S4o entry 1: the parent of a class is an instance `toMonad` of a toolchain class (foreign; Lean registers the later syntax: the wide side)
import Lean
open Lean Parser
class MyMonadLike (m : Type → Type) extends Monad m
syntax "fooW" : term
#check fooW
