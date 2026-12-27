-- DESIGN 1.7: the `match` inside a `by` block first, then a syntax name with two indices
#guard_expr (by exact match (3 : Nat) with | 0 => 1 | _ => 2 : Nat) =~ 2
syntax (name := match_1_2) "zzA" : term
