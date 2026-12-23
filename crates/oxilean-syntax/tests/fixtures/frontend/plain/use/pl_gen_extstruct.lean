-- W11 S4v (rule (f), finding A-F2, reviewer A's probe): `attribute [ext] Add` declares
-- `Add.ext` and `Add.ext_iff`; both `syntax (name := …)` are refused.
attribute [ext] Add
syntax (name := Add.ext) "tokC" : term
#check (tokC)
syntax (name := Add.ext_iff) "tokC2" : term
#check (tokC2)
