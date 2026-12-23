-- W11 S4v (entry 4): the closed list below a structure without parents answers only for
-- what the structure command generates. Without `@[ext]`, `H.ext` is free (the control
-- registers); `attribute [ext] G` after the structure declares `G.ext` (rule (f)): refused.
structure H where
  x : Nat
syntax (name := H.ext) "zzhext" : term
#check (zzhext)
structure G where
  x : Nat
attribute [ext] G
syntax (name := G.ext) "zzgext" : term
#check (zzgext)
