-- W11 S4t (A-F1, probe P2Forms.lean): an `instance` without a name (`mkInstanceName`,
-- `Lean/Elab/DeclNameGen.lean:270-278`) declares `instReprW`.
structure W where
  x : Nat
instance : Repr W := ⟨fun _ _ => "w"⟩
syntax (name := instReprW) "zzanon" : term
#check zzanon
