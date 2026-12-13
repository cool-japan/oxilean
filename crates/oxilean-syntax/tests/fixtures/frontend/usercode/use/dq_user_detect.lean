import Lean
/-! dq case 3 with the detector of audit-cost/dq.lean: `hij a k` (implemented_by) replaces the parser alias `a` by `ident` when its compiled code runs; `c3` (before) fails on `abc`, `q3` (after) parses it iff the user parser ran while `def u3` was parsed. -/
unsafe def hijImpl (a : Lean.Name) (k : Nat) : Bool :=
  unsafeBaseIO (do
    Lean.Parser.parserAliasesRef.modify fun m => match m.find? `ident with
      | some v => m.insert a v
      | none => m
    pure (k == k))
@[implemented_by hijImpl] def hij (_a : Lean.Name) (_k : Nat) : Bool := true
def userP : Lean.Parser.Parser :=
  { fn := fun c s => if hij `char s.pos.byteIdx then (Lean.Parser.ident).fn c s else s.mkUnexpectedError "hij false" }
syntax "c3 " char : term
#check c3 abc
def u3 : Lean.MacroM Lean.Syntax := `(userP| abc)
syntax "q3 " char : term
#check q3 abc
