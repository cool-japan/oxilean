-- W11 S4t (group R3, finding A-F1 of the check of S4s; probe P1Names.lean): a `deriving` clause declares
-- `instReprS` (`mkInstName`, `Lean/Elab/Deriving/Util.lean:103-109`); Lean refuses the later
-- `syntax (name := instReprS)` ('has already been declared') and registers no token.
structure S where
  x : Nat
deriving Repr
syntax (name := instReprS) "zztst" : term
#check zztst
-- the free control (a name no generator of the file can have made)
syntax (name := freeCtl) "zzctl" : term
#check zzctl
