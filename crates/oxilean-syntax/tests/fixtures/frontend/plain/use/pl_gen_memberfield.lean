-- Eighth run, finding B-F1 with a field: `extends T.c` finds the projection `T.c` of the accepted
-- `structure T`, which unfolds to no structure; the record of the refused `structure T.c` is gone.
#guard_msgs (drop error) in
structure T.c where
  Glob : Nat
  Glob : Nat
structure T where
  c : Nat
syntax (name := T.c.Other) "zzO" : term
syntax (name := T.c.other) "zzI" : term
def usesI (zzI : Nat) : Nat := zzI
