-- W11 S4t (A-F1, probe P2Forms.lean): the command form `deriving instance … for …`.
structure S where
  x : Nat
deriving instance Repr for S
syntax (name := instReprS) "zzcmd" : term
#check zzcmd
