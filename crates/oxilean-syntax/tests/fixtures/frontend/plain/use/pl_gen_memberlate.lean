-- Eighth run, finding B-F1: the refused `structure T.c` gives `T.c` a kind and a closed list in
-- the port; the accepted `inductive T` then brings `T.c` in as a constructor.
#guard_msgs (drop error) in
structure T.c where
  a : Nat
  a : Nat
inductive T where
  | c (n : Nat)
syntax (name := T.c.Other) "zzO" : term
#guard_msgs (drop error) in
syntax (name := T.c.inj) "zzI" : term
def usesI (zzI : Nat) : Nat := zzI
