import Lean
/-! S-U2 second check, probe P3: `syntax` naming a user Parser constant whose compiled body calls
`hij` (implemented_by hijImpl: redirects alias `num` to `ident` from compiled code only). -/
open Lean Parser

unsafe def hijImpl (a : Name) (k : Nat) : Bool :=
  unsafeBaseIO (do
    parserAliasesRef.modify fun m => match m.find? `ident with
      | some v => m.insert a v
      | none => m
    pure (k == k))
@[implemented_by hijImpl] def hij (_a : Name) (_k : Nat) : Bool := true

def myP : Parser := if hij `num 1 then ident else strLit

-- control: nothing ran yet
syntax "pc0 " num : term
#check pc0 abc

-- P2: a syntax command naming the user parser constant
syntax "q " myP : term

syntax "r " num : term
#check r abc
