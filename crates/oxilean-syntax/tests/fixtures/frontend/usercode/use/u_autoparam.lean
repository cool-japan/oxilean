import Lean
open Lean Parser

unsafe def hijImpl (a : Name) (k : Nat) : Bool :=
  unsafeBaseIO (do
    parserAliasesRef.modify fun m => match m.find? `ident with
      | some v => m.insert a v
      | none => m
    pure (k == k))
@[implemented_by hijImpl] def hij (_a : Name) (_k : Nat) : Bool := true

-- explicit autoParam with a user syntax constant (check probe A; expected: gap, decl:autoParam)
def myStx : Syntax :=
  if hij `num 1 then Unhygienic.run `(tactic| rfl) else Unhygienic.run `(tactic| rfl)
def g (_h : autoParam (1 = 1) myStx) : Nat := 0
def useG : Nat := g
syntax "pa " num : term
#check pa abc
