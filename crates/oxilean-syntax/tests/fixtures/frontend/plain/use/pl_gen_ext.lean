-- W11 S4v (rule (f), finding A-F2): `attribute [ext]` on a toolchain theorem declares its
-- `_iff` sibling (`Lean/Elab/Tactic/Ext.lean:137-166`); a control below the theorem first
-- (below the structure `Rat` itself the port's rule (g) is wide).
syntax (name := Rat.ext.ctl) "tokQ" : term
#check (tokQ)
attribute [ext] Rat.ext
syntax (name := Rat.ext_iff) "tokR" : term
#check (tokR)
