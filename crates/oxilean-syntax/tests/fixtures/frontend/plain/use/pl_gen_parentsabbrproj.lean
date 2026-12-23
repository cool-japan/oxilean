-- W11 S4v, fourth run: a named parent projection where the port cannot place the parent (an
-- abbreviation): no record of the structure, so only the written auxiliary names of rule
-- (a)'s narrowing (`structParent`, `Lean/Parser/Command.lean:306-307`) put `G.h` in doubt.
-- Lean declares the projection `G.h` and refuses the `syntax`.
structure A where
  a : Nat
abbrev A' := A
structure G extends h : A' where
  g : Nat
syntax (name := G.h) "tokVd" : term
#check (tokVd)
