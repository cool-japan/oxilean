-- W11 S4n instance 4: E4 under conditions that change only what a DEFINITION elaborates to (an instance from outside the toolchain of a toolchain class, an option off the list): the toolchain deriving handlers generate declarations only, so the parser state after them is the plain one
import Lean
open Lean Parser
inductive Foo where
  | a
  | b
instance myOfNat : OfNat Nat 1024 := ⟨5⟩
instance myAndThen : AndThen Parser := ⟨fun a _ => a⟩
set_option maxSynthPendingDepth 2
deriving instance Repr, BEq, Hashable, DecidableEq, Inhabited for Foo
structure Bar where
  x : Nat
  deriving Repr, BEq, Hashable
inductive Baz where
  | c (n : Nat)
  deriving Repr, DecidableEq, Ord
#check repr Foo.a
#check (Foo.a == Foo.b, hash Foo.a, decide (Foo.a = Foo.b))
#check ({ x := 1 } : Bar) == { x := 2 }
#check compare (Baz.c 1) (Baz.c 2)
