-- W11 S4v (entry 4): the conditional members of the closed list below a structure without
-- parents. `@[ext]` on the structure declares `E.ext` and `E.ext_iff`
-- (`Lean/Elab/Tactic/Ext.lean:121-166`): both refused. The control `E.free_name` registers.
@[ext] structure E where
  x : Nat
syntax (name := E.free_name) "zzefree" : term
#check (zzefree)
syntax (name := E.ext) "zzeext" : term
#check (zzeext)
