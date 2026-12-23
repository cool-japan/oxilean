-- W11 S4v, third run, item 1 (rule (a) per kind of constant): a declaration whose own name Lean
-- may have generated gets no kind. `Ev.below` is generated for the inductive predicate (an
-- inductive type with its own recursor); Lean refuses `theorem Ev.below`, and `Ev.below.rec` is
-- declared: the list of a theorem must not answer below `Ev.below`. (A `def` with a scalar value
-- would stop the port earlier, at the name check of a parser definition.)
inductive Ev : Nat → Prop
  | z : Ev 0
  | s : Ev n → Ev (n + 2)
theorem Ev.below : True := trivial
syntax (name := Ev.free_name) "zzefree" : term
#check (zzefree)
syntax (name := Ev.below.rec) "zzebelow" : term
#check (zzebelow)
