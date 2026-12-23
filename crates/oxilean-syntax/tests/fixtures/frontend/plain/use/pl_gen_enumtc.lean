-- W11 S4v (rule (f), finding A-F5): `deriving instance DecidableEq` on a toolchain
-- enumeration declares `T.ofNat` (`Lean/Elab/Deriving/DecEq.lean:221-269`); Lean refuses the
-- later `syntax (name := T.ofNat)`. Run with and without the opt-in.
deriving instance DecidableEq for Std.Format.FlattenBehavior
syntax (name := Std.Format.FlattenBehavior.ofNat) "tokD" : term
#check (tokD)
