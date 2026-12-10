module
public import Lean.Parser.Term
syntax "z1" Lean.Parser.Term.app : term
def c1 := z1 f x
syntax "z2" Lean.Parser.Level.num : term
def c2 := z2 1
local syntax "z3" Lean.Parser.Term.app : term
def c3 := z3 f x
syntax "z4" Lean.Parser.Attr.simp : term
def c4 := z4 simp
macro "z5" Lean.Parser.Level.num : term => `(0)
def c5 := z5 2
open Lean.Parser.Term in
syntax "z6" app : term
def c6 := z6 f x
syntax "z7" Lean.Parser.hexnum : term
def c7 := z7 0x1
syntax "z8" Lean.Parser.Command.InternalSyntax.end_local_scope : term
def c8 := z8 end_local_scope
syntax "z10" Lean.termM!_ : term
def c10 := z10 m! "a"
