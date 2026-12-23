-- W11 S4v, third run, item 1 (rule (a) per kind of constant): below a constant made by `def`,
-- `theorem`, `abbrev`, `opaque` or `axiom` Lean generates only the names of its generators'
-- lists (`env::generated::definition_component_generated`): a free lowercase name registers
-- below each kind; `d.match_1`, the matcher of `d` (`Lean/Elab/Match.lean:1159`), is refused.
def d (n : Nat) : Nat := match n with | 0 => 1 | _ => 2
theorem t : True := trivial
abbrev a := Nat
opaque o : Nat
axiom x : True
syntax (name := d.free_name) "zzdfree" : term
syntax (name := t.free_name) "zztfree" : term
syntax (name := a.free_name) "zzafree" : term
syntax (name := o.free_name) "zzofree" : term
syntax (name := x.free_name) "zzxfree" : term
#check (zzdfree)
#check (zztfree)
#check (zzafree)
#check (zzofree)
#check (zzxfree)
syntax (name := d.match_1) "zzdmatch" : term
#check (zzdmatch)
