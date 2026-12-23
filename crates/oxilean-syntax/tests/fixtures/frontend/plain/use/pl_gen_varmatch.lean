-- The matcher of a `match` in a binder of a `variable` command is a private constant `match_<n>`
-- of the root namespace (`n` depends on the commands before it).
variable (x : Fin (match (3 : Nat) with | 0 => 1 | _ => 2))
syntax (name := match_x) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := match_1) "zz1" : term
example (zz1 : Nat) : Nat := zz1
