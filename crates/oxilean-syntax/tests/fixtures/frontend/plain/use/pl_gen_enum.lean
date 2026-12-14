-- W11 S4t (A-F1, probe P2Forms.lean): `DecidableEq` on an enumeration adds `E.ofNat`
-- (`Lean/Elab/Deriving/DecEq.lean:221-260`).
inductive E where
  | a
  | b
  deriving DecidableEq
syntax (name := E.ofNat) "zzenum" : term
#check zzenum
