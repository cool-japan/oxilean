-- W11 S4n entry 4, control (narrowed in S4o): instances whose CLASS is declared outside the toolchain cannot match a goal of the toolchain's parser terms; the SizeOf instances Lean makes for the types are not counted
import Lean
open Lean Parser
structure S where
  x : Nat
class MyC (α : Type) where
  v : α
instance : MyC Nat := ⟨5⟩
instance instMyCS : MyC S := ⟨⟨1⟩⟩
inductive T where
  | a
  | b
class inductive MyI : Type where
  | mk : MyI
instance : MyI := MyI.mk
syntax "fooS" : term
def pS : Parser := ident >> ident
syntax "fooS2 " pS : term
#check fooS
#check fooS2 a b
