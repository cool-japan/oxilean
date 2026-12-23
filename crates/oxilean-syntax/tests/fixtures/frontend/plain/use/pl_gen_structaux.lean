-- W11 S4v (entry 4, finding B-F10): auxiliary declarations made while a structure is the
-- declaration being elaborated (`Term.withDeclName view0.declName`,
-- `Lean/Elab/MutualInductive.lean:1567`): a `match` in a default value. Is `M.match_1` declared?
-- Control: `M.free_name` registers.
structure M where
  x : Nat := match (0 : Nat) with | 0 => 1 | _ => 2
syntax (name := M.free_name) "zzmfree" : term
#check (zzmfree)
syntax (name := M.match_1) "zzmatch" : term
#check (zzmatch)
syntax (name := M.proof_1) "zzproof" : term
#check (zzproof)
