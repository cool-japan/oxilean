-- W11 S4v, third run, item 2, the side still wider than Lean: a parent the port cannot place
-- (an abbreviation that unfolds to a structure: Lean takes `whnf` of the parent type,
-- `Lean/Elab/Structure.lean:877`) keeps every name below the structure in doubt. Lean
-- registers `F.free_name`.
structure A where
  a : Nat
abbrev A' := A
structure F extends A' where
  f : Nat
syntax (name := F.free_name) "tokVa" : term
#check (tokVa)
