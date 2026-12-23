-- W11 S4v, fifth run (finding A1): the target of a declaring attribute is a private structure,
-- named by its user name. The control first: no attribute below another private structure.
private structure PS0 where
  x : Nat
syntax (name := PS0.ext) "zzP0" : term
#check (zzP0)
private structure PS where
  x : Nat
attribute [ext] PS
syntax (name := PS.ext) "zzP1" : term
#check (zzP1)
